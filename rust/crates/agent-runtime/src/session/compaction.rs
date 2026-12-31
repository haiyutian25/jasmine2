//! Foreground compaction via a normal model request or a local window reset.
use super::*;
use crate::compact::reset_window_history_with_policy;
use crate::context_budget::approximate_tokens;

impl Session<'_> {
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

    /// The pending prompt contributes only typed UTF-8 text. A window reset
    /// never reserves room for it, since that would erase history prematurely.
    fn pending_tokens(&self, messages: &[Message], end: usize, accum: &TurnAccum) -> i64 {
        if self.config.compaction.token_budget || end <= 1 || end == messages.len() {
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
        if end <= 1 || (post_turn && self.config.compaction.token_budget) {
            return Ok(false);
        }
        let status = self.budget_status(accum, &messages[..end], tools);
        let input = self.pending_tokens(messages, end, accum);
        let before_input = input > 0 && status.input_reaches_limit(input, false);
        let due = if post_turn {
            status.turn_end_compaction_threshold_reached
        } else {
            status.token_limit_reached || before_input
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
            let history = &messages[1..end];
            let mut summary = None;
            let mut replacement = if self.config.compaction.token_budget {
                reset_window_history_with_policy(history, self.config.retention())
            } else {
                let (text, dropped) = self.generate_summary(&messages[..end], accum, &mut sink)?;
                let compacted = build_compacted_history_after_retry(
                    history,
                    &format_summary_text(&text),
                    dropped,
                );
                summary = Some(text);
                compacted
            };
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
            if let Some(text) = summary {
                sink.event.summary_chars = text.chars().count();
                sink.event.summary = Some(text);
            }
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
