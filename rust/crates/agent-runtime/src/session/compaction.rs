//! 摘要使用本轮的普通模型接口，生成成功并保存后才替换上下文。
use super::*;
use crate::context_budget::approximate_tokens;

impl Session<'_> {
    /// 选择仅对本次压缩的源位置有效。暂存改动，摘要或落盘失败时不修改旧上下文。
    fn choose_pins(
        &self,
        history: &[Message],
        reason: CompactionReason,
    ) -> Result<Option<Vec<Message>>, Failure> {
        let choices: Vec<_> = history
            .iter()
            .enumerate()
            .filter(|(_, m)| crate::compact::can_pin(m))
            .collect();
        let mut source = None;
        if !choices.is_empty()
            && let Some(ids) = self.listener.select_pins(reason, &choices, self.cancel)
        {
            let selected: std::collections::HashSet<_> = ids.into_iter().collect();
            for (i, original) in choices {
                let pin = selected.contains(&i);
                if pin == original.context.is_pinned() {
                    continue;
                }
                let message = &mut source.get_or_insert_with(|| history.to_vec())[i];
                message.context.retain_across_windows = pin.then_some(true);
                if pin && message.role == Role::Assistant {
                    message.reasoning_content = None;
                }
            }
        }
        ensure_active(self.cancel)?;
        Ok(source)
    }

    pub(super) fn audio_route(&self) -> Option<AudioRoute> {
        if !self.config.modalities().1 {
            return None;
        }
        Some(AudioRoute {
            model: self.config.model.clone(),
            scope: self.provider.audio_scope()?,
        })
    }

    pub(super) fn project<'a>(&self, messages: &'a [Message]) -> Cow<'a, [Message]> {
        let (images, audio) = self.config.modalities();
        if (images && audio) || messages.iter().all(|m| m.media.is_empty()) {
            return Cow::Borrowed(messages);
        }
        let mut request = messages.to_vec();
        compact_media::project(&mut request, images, audio);
        Cow::Owned(request)
    }

    pub(super) fn commit_replacement(&self, messages: &[Message]) -> Result<(), Failure> {
        ensure_active(self.cancel)?;
        if let Some(history) = self.history_sink {
            history.commit_context(messages).map_err(Failure::runtime)?;
        }
        Ok(())
    }

    pub(super) fn commit_projection(
        &self,
        messages: &[Message],
        accum: &mut TurnAccum,
    ) -> Result<(), Failure> {
        self.commit_replacement(messages)?;
        accum.reset_context_reporting();
        Ok(())
    }

    /// 仅估算待发送的 UTF-8 文字。新输入不进入本次摘要请求。
    fn pending_tokens(messages: &[Message], end: usize, accum: &TurnAccum) -> i64 {
        if end == messages.len() {
            return 0;
        }
        let unsampled = &messages[accum.reported_message_count.clamp(1, end)..end];
        if unsampled.iter().any(|m| {
            m.context.kind == ContextKind::Developer
                || (m.is_standalone_tool_output()
                    && m.context.key.as_deref() == Some("proposed_plan"))
        }) {
            return 0;
        }
        let bytes = messages.last().map_or(0, |input| {
            compact_media::user_text_parts(input)
                .map(str::len)
                .fold(0usize, usize::saturating_add)
        });
        approximate_tokens(bytes)
    }

    pub(super) fn auto_compact(
        &self,
        messages: &mut Vec<Message>,
        pending: usize,
        tools: &[ToolSpec],
        accum: &mut TurnAccum,
        post_turn: bool,
    ) -> Result<bool, Failure> {
        let end = messages.len() - pending;
        if end <= 1 {
            return Ok(false);
        }
        let status = self.budget_status(accum, &messages[..end], tools);
        let due = if post_turn {
            status.turn_end_compaction_threshold_reached
        } else {
            status.input_reaches_limit(Self::pending_tokens(messages, end, accum))
        };
        if due {
            let reason = if post_turn {
                CompactionReason::PostTurn
            } else {
                CompactionReason::Budget
            };
            self.compact_history(messages, end, tools, accum, reason)?;
        }
        Ok(due)
    }

    pub(super) fn compact_history(
        &self,
        messages: &mut Vec<Message>,
        end: usize,
        tools: &[ToolSpec],
        accum: &mut TurnAccum,
        reason: CompactionReason,
    ) -> Result<(), Failure> {
        ensure_active(self.cancel)?;
        let source = self.choose_pins(&messages[1..end], reason)?;
        accum.compactions += 1;
        let mut sink = CompactionSink {
            listener: self.listener,
            retries: self.retries,
            last_progress: None,
            event: CompactionEvent {
                id: accum.compactions,
                reason,
                phase: CompactionPhase::Started,
                before_tokens: accum.active_context_tokens(messages, tools),
                after_tokens: None,
                context_size: self.config.resolved_context_window(),
                before_messages: messages.len() - 1,
                after_messages: None,
                summary_chars: 0,
                summary: None,
                retries: 0,
            },
        };
        sink.emit(CompactionPhase::Started);
        let result = (|| {
            let (summary, dropped) = self.generate_summary(&messages[..end], accum, &mut sink)?;
            let mut replacement = build_compacted_history_after_retry(
                source.as_deref().unwrap_or(&messages[1..end]),
                &format_summary_text(&summary),
                dropped,
            );
            // A new host value supersedes an older one even when this turn's
            // input was protected from the summary. Leave the suffix intact.
            let updates: std::collections::HashSet<_> = messages[end..]
                .iter()
                .filter_map(|m| m.context.active_key())
                .collect();
            if !updates.is_empty() {
                replacement.retain(|m| {
                    !m.context
                        .active_key()
                        .is_some_and(|key| updates.contains(&key))
                });
            }
            replacement.insert(0, messages[0].clone());
            replacement.extend_from_slice(&messages[end..]);
            self.commit_projection(&replacement, accum)?;
            *messages = replacement;
            sink.event.summary_chars = summary.chars().count();
            sink.event.summary = Some(summary);
            sink.event.after_tokens = Some(accum.active_context_tokens(messages, tools));
            sink.event.after_messages = Some(messages.len() - 1);
            Ok(())
        })();
        sink.emit(match &result {
            Ok(()) => CompactionPhase::Completed,
            Err(Failure { error, .. }) if error.code == "E_CANCELLED" => CompactionPhase::Cancelled,
            Err(_) => CompactionPhase::Failed,
        });
        result
    }
}
