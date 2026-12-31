//! 本地会话历史存储：每个会话一个 JSON 文件，支持新建会话 ID、列出、读取、保存与删除。
//!
//! 存储由 Rust 侧负责，Android 只通过 FFI 做展示与操作。

use agent_protocol::{Message, Role, now_millis};
use agent_usage::UsageByCategory;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

const DEFAULT_TITLE: &str = "新对话";

/// 会话列表概要（侧边栏历史列表使用，仅元数据，不做任何对话摘要）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at_ms: u64,
    pub message_count: u32,
}

/// 持久化的上下文用量事实（对应 history fact type="context-usage"）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsageFact {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub timestamp: u64,
    pub context_tokens: i64,
    pub usage_by_category: UsageByCategory,
    /// 展示沿用 prompt_tokens，预算单独记录已覆盖的输入和输出。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<ContextBudgetSnapshot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBudgetSnapshot {
    pub active_tokens: i64,
    pub prefill_input_tokens: Option<i64>,
    pub message_count: usize,
}

/// 完整记录中 [0, through) 对应的模型上下文。后续消息只写一次。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CompactedContext {
    through: usize,
    replacement: Vec<Message>,
    usage_start: usize,
}

/// 完整的会话记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation<M = Vec<Message>> {
    pub id: String,
    pub title: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub messages: M,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_usage: Vec<ContextUsageFact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    compacted: Option<CompactedContext>,
}

impl Conversation {
    /// 压缩前的统计保留以便审计，但不再反映当前窗口。
    pub fn current_usage(&self) -> Option<&ContextUsageFact> {
        let start = self.compacted.as_ref().map_or(0, |c| c.usage_start);
        self.context_usage.get(start..)?.last()
    }

    pub fn into_active_messages(self) -> Vec<Message> {
        let Some(mut context) = self.compacted else {
            return self.messages;
        };
        context
            .replacement
            .extend(self.messages.into_iter().skip(context.through));
        context.replacement
    }
}

// 摘要只作可重建缓存。文件大小和修改时间用于发现崩溃后未同步的索引项。
#[derive(Debug, Serialize, Deserialize)]
struct IndexEntry {
    summary: ConversationSummary,
    len: u64,
    modified: std::time::SystemTime,
}

impl IndexEntry {
    fn from_file(path: &Path, conversation: &Conversation<impl AsRef<[Message]>>) -> Option<Self> {
        let metadata = path.metadata().ok()?;
        Some(Self {
            summary: ConversationSummary {
                id: conversation.id.clone(),
                title: conversation.title.clone(),
                updated_at_ms: conversation.updated_at_ms,
                message_count: display_message_count(conversation.messages.as_ref()),
            },
            len: metadata.len(),
            modified: metadata.modified().ok()?,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        path.metadata().is_ok_and(|metadata| {
            metadata.len() == self.len && metadata.modified().ok() == Some(self.modified)
        })
    }
}

type Index = HashMap<String, IndexEntry>;

#[derive(Default, Debug)]
struct StoreState {
    pending: HashMap<String, u64>,
    turns: HashMap<String, TurnBase>,
    index: Option<Index>,
}

/// 每次启动回合时分配。检查与写文件在同一把锁内，旧回合不能覆盖新回合或复活已删会话。
#[derive(Debug)]
pub struct Turn {
    id: String,
    generation: u64,
    pub initial_budget: Option<ContextBudgetSnapshot>,
}

// 代次与基线通过同一把存储锁更新。哈希只用于内存中的前缀比较，不依赖跨版本稳定性。
#[derive(Debug)]
struct TurnBase {
    generation: u64,
    count: usize,
    transcript_count: usize,
    visible_count: u32,
    compacted: bool,
    hash: u64,
    updated_at_ms: u64,
}

impl TurnBase {
    fn prefix_hash<'a>(messages: impl IntoIterator<Item = &'a Message>) -> u64 {
        let mut hash = DefaultHasher::new();
        for message in messages {
            message.hash(&mut hash);
        }
        hash.finish()
    }

    fn new(
        generation: u64,
        messages: &[Message],
        updated_at_ms: u64,
        compacted: Option<&CompactedContext>,
    ) -> Self {
        let (prefix, tail) = match compacted {
            Some(c) => (c.replacement.as_slice(), &messages[c.through..]),
            None => (&[][..], messages),
        };
        Self {
            generation,
            count: prefix.len() + tail.len(),
            transcript_count: messages.len(),
            visible_count: display_message_count(messages),
            compacted: compacted.is_some(),
            hash: Self::prefix_hash(prefix.iter().chain(tail)),
            updated_at_ms,
        }
    }

    fn matches_prefix(&self, messages: &[Message]) -> bool {
        // 已压缩的会话按模型可见前缀做增量保存，不能直接覆盖完整聊天记录。
        if (!self.compacted && (self.count == 0 || messages.len() == self.count))
            || messages.len() < self.count
        {
            return false;
        }
        Self::prefix_hash(&messages[..self.count]) == self.hash
    }
}

// 主文件替换成功、旧检查点尚未删除时可能中断。即使消息数相同也要验证基线版本。
#[derive(Serialize, Deserialize)]
struct Checkpoint<M = Vec<Message>> {
    base_count: usize,
    #[serde(default)]
    base_updated_at_ms: Option<u64>,
    updated_at_ms: u64,
    messages: M,
}

impl Turn {
    pub fn conversation_id(&self) -> &str {
        &self.id
    }

    fn check<'a>(&self, state: &'a StoreState) -> Result<&'a TurnBase, String> {
        state
            .turns
            .get(&self.id)
            .filter(|base| base.generation == self.generation)
            .ok_or_else(|| "会话已删除或回合已过期".to_string())
    }
}

#[derive(Debug)]
pub struct ConversationStore {
    root: PathBuf,
    counter: AtomicU64,
    state: Mutex<StoreState>,
}

impl ConversationStore {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&root)
            .map_err(|error| format!("创建会话目录失败 {}：{error}", root.display()))?;
        Ok(Self {
            root,
            counter: AtomicU64::new(0),
            state: Mutex::new(StoreState::default()),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StoreState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn new_conversation_id(&self) -> String {
        self.reserve().id
    }

    pub fn reserve(&self) -> Conversation {
        let now = now_millis();
        let mut state = self.lock();
        let id = loop {
            let sequence = self.counter.fetch_add(1, Ordering::SeqCst);
            let id = format!("conv_{now}_{sequence}");
            if !self.path_for(&id).exists() {
                break id;
            }
        };
        state.pending.insert(id.clone(), now);
        Conversation {
            id,
            title: DEFAULT_TITLE.to_string(),
            created_at_ms: now,
            updated_at_ms: now,
            messages: Vec::new(),
            context_usage: Vec::new(),
            compacted: None,
        }
    }

    pub fn is_pending(&self, id: &str) -> bool {
        self.lock().pending.contains_key(id)
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("summaries-v1.idx")
    }

    fn persist_index(&self, index: &Index) {
        // 索引写入失败不能让已提交的会话变成失败，下次启动从原文件恢复。
        let path = self.index_path();
        if let Ok(bytes) = serde_json::to_vec(index) {
            if write_atomic(&path, &bytes).is_ok() {
                return;
            }
        }
        let _ = fs::remove_file(path);
    }

    fn restore_index(&self) -> std::io::Result<Index> {
        let mut cached: Index = fs::read(self.index_path())
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let mut index = Index::new();
        let mut changed = false;
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if path.extension().and_then(|v| v.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|v| v.to_str())
                .filter(|id| is_valid_id(id))
            else {
                continue;
            };
            if let Some(entry) = cached.remove(id).filter(|e| {
                e.summary.id == id && e.matches(&path) && !path.with_extension("turn").exists()
            }) {
                index.insert(id.to_owned(), entry);
                continue;
            }
            changed = true;
            if let Some(entry) = read_conversation_file(&path)
                .filter(|c| c.id == id)
                .and_then(|c| IndexEntry::from_file(&path, &c))
            {
                index.insert(id.to_owned(), entry);
            }
        }
        if changed || !cached.is_empty() {
            self.persist_index(&index);
        }
        Ok(index)
    }

    pub fn list(&self) -> Vec<ConversationSummary> {
        let mut state = self.lock();
        if state.index.is_none() {
            state.index = self.restore_index().ok();
        }
        let Some(index) = state.index.as_ref() else {
            return Vec::new();
        };
        let mut summaries: Vec<_> = index.values().map(|entry| entry.summary.clone()).collect();
        drop(state);
        summaries.sort_by(|left, right| {
            right
                .updated_at_ms
                .cmp(&left.updated_at_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        summaries
    }

    pub fn load(&self, id: &str) -> Option<Conversation> {
        if !is_valid_id(id) {
            return None;
        }
        let _guard = self.lock();
        read_conversation_file(&self.path_for(id)).filter(|c| c.id == id)
    }

    /// 加载历史和取得写入代次必须不可分割，避免读到旧历史后覆盖新的提交。
    pub fn begin_turn(&self, id: &str) -> Option<(Turn, Vec<Message>)> {
        if !is_valid_id(id) {
            return None;
        }
        let mut state = self.lock();
        let generation = self.counter.fetch_add(1, Ordering::SeqCst);
        let (base, messages, initial_budget) = if state.pending.contains_key(id) {
            (TurnBase::new(generation, &[], 0, None), Vec::new(), None)
        } else {
            let path = self.path_for(id);
            let conversation = read_conversation_file(&path).filter(|c| c.id == id)?;
            if path.with_extension("turn").exists() {
                self.write_locked(&mut state, &conversation).ok()?;
            }
            let base = TurnBase::new(
                generation,
                &conversation.messages,
                conversation.updated_at_ms,
                conversation.compacted.as_ref(),
            );
            let budget = conversation.current_usage().and_then(|fact| {
                if let Some(budget) = fact.budget {
                    // 中断可能留下新输入或工具结果，旧的统计不能覆盖这些消息。
                    return (budget.message_count <= base.count).then_some(budget);
                }
                // 旧文件只有 prompt_tokens。
                (fact.context_tokens > 0).then_some(ContextBudgetSnapshot {
                    active_tokens: fact.context_tokens,
                    prefill_input_tokens: None,
                    message_count: base.count.saturating_sub(usize::from(
                        conversation
                            .messages
                            .last()
                            .is_some_and(|m| m.role == Role::Assistant),
                    )),
                })
            });
            (base, conversation.into_active_messages(), budget)
        };
        state.turns.insert(id.to_owned(), base);
        Some((
            Turn {
                id: id.to_owned(),
                generation,
                initial_budget,
            },
            messages,
        ))
    }

    /// 最近一次完整提交已写入用户消息或工具组。原子合并检查点并仅替换模型视图。
    pub fn save_compaction(&self, turn: &Turn, replacement: &[Message]) -> Result<(), String> {
        let mut state = self.lock();
        turn.check(&state)?;
        if replacement.is_empty() {
            return Err("压缩后的上下文为空，已保留原始历史".to_string());
        }
        let mut stored = read_conversation_file(&self.path_for(&turn.id))
            .filter(|c| c.id == turn.id)
            .ok_or_else(|| "压缩前的会话记录无法读取".to_string())?;
        stored.compacted = Some(CompactedContext {
            through: stored.messages.len(),
            replacement: replacement.to_vec(),
            usage_start: stored.context_usage.len(),
        });
        stored.updated_at_ms = now_millis().max(stored.updated_at_ms.saturating_add(1));
        self.write_locked(&mut state, &stored)
    }

    /// 运行时只提交已配对的工具组。序列化时借用快照，避免每次落盘深拷贝全部消息。
    pub fn save_turn_snapshot(&self, turn: &Turn, messages: &[Message]) -> Result<(), String> {
        let mut state = self.lock();
        self.save_snapshot_locked(&mut state, turn, messages)
    }

    fn save_snapshot_locked(
        &self,
        state: &mut StoreState,
        turn: &Turn,
        messages: &[Message],
    ) -> Result<(), String> {
        let base = turn.check(state)?;
        if !base.matches_prefix(messages) {
            if base.compacted {
                return Err("模型上下文与压缩检查点不一致，已保留完整会话记录".to_string());
            }
            return self.save_locked(state, &turn.id, messages).map(|_| ());
        }
        let path = self.path_for(&turn.id);
        if !path.is_file() {
            return Err("会话文件已不存在".into());
        }
        if messages.len() == base.count && !path.with_extension("turn").exists() {
            return Ok(());
        }
        let checkpoint = Checkpoint {
            base_count: base.transcript_count,
            base_updated_at_ms: Some(base.updated_at_ms),
            updated_at_ms: now_millis().max(base.updated_at_ms.saturating_add(1)),
            messages: &messages[base.count..],
        };
        let visible_count = base
            .visible_count
            .saturating_add(display_message_count(checkpoint.messages));
        let encoded = serde_json::to_vec(&checkpoint).map_err(|e| e.to_string())?;
        write_atomic(&path.with_extension("turn"), &encoded)
            .map_err(|e| format!("写入回合检查点失败：{e}"))?;
        // Listing during an active turn needs the visible count. Only persist the
        // rebuildable index at full commits; a .turn file invalidates old entries.
        if let Some(index) = &mut state.index {
            if let Some(entry) = index.get_mut(&turn.id) {
                entry.summary.updated_at_ms = checkpoint.updated_at_ms;
                entry.summary.message_count = visible_count;
            } else {
                state.index = None;
            }
        }
        Ok(())
    }

    pub fn save_turn(
        &self,
        turn: &Turn,
        mut messages: Vec<Message>,
    ) -> Result<Conversation, String> {
        let mut state = self.lock();
        let base = turn.check(&state)?;
        agent_protocol::message::repair_tool_history(&mut messages);
        if base.compacted {
            // 调用者持有的是当前模型上下文。沿用增量提交路径，避免用摘要覆盖完整记录。
            self.save_snapshot_locked(&mut state, turn, &messages)?;
            let merged = read_conversation_file(&self.path_for(&turn.id))
                .filter(|c| c.id == turn.id)
                .ok_or_else(|| "回合检查点无法读取".to_string())?;
            self.write_locked(&mut state, &merged)?;
            return Ok(merged);
        }
        self.save_locked(&mut state, &turn.id, messages)
    }

    /// 非会话任务的直接写入也只接受预分配或已落盘的 ID，不能绕过回合代次。
    pub fn save_messages(
        &self,
        id: &str,
        mut messages: Vec<Message>,
    ) -> Result<Conversation, String> {
        if !is_valid_id(id) {
            return Err(format!("非法的会话 ID：{id}"));
        }
        let mut state = self.lock();
        if state.turns.contains_key(id) {
            return Err("请使用回合写入".to_string());
        }
        agent_protocol::message::repair_tool_history(&mut messages);
        self.save_locked(&mut state, id, messages)
    }

    fn save_locked<M: AsRef<[Message]> + Serialize>(
        &self,
        state: &mut StoreState,
        id: &str,
        messages: M,
    ) -> Result<Conversation<M>, String> {
        let path = self.path_for(id);
        let (created_at_ms, updated_at_ms, context_usage) =
            if let Some(created) = state.pending.get(id) {
                (*created, now_millis(), Vec::new())
            } else {
                // 此处只复用创建时间和用量事实，跳过旧消息的分配与修复。
                let existing: Conversation<serde::de::IgnoredAny> = fs::read(&path)
                    .ok()
                    .and_then(|raw| {
                        serde_json::from_slice::<Conversation<serde::de::IgnoredAny>>(&raw).ok()
                    })
                    .filter(|c| c.id == id)
                    .ok_or_else(|| format!("会话不存在或无法读取：{id}"))?;
                // 同一毫秒内连续写入或系统时钟回拨也不能复用旧基线。
                let updated = now_millis().max(existing.updated_at_ms.saturating_add(1));
                (existing.created_at_ms, updated, existing.context_usage)
            };
        let conversation = Conversation {
            id: id.to_string(),
            title: derive_title(messages.as_ref()),
            created_at_ms,
            updated_at_ms,
            messages,
            context_usage,
            compacted: None,
        };
        self.write_locked(state, &conversation)?;
        state.pending.remove(id);
        Ok(conversation)
    }

    fn write_locked(
        &self,
        state: &mut StoreState,
        conversation: &Conversation<impl AsRef<[Message]> + Serialize>,
    ) -> Result<(), String> {
        let path = self.path_for(&conversation.id);
        write_stored(&path, conversation)?;
        if let Some(base) = state.turns.get_mut(&conversation.id) {
            *base = TurnBase::new(
                base.generation,
                conversation.messages.as_ref(),
                conversation.updated_at_ms,
                conversation.compacted.as_ref(),
            );
        }
        let _ = fs::remove_file(path.with_extension("turn"));
        if let Some(index) = &mut state.index {
            if let Some(entry) = IndexEntry::from_file(&path, conversation) {
                index.insert(conversation.id.clone(), entry);
                self.persist_index(index);
            } else {
                state.index = None;
                let _ = fs::remove_file(self.index_path());
            }
        }
        Ok(())
    }

    pub fn append_turn_usage(&self, turn: &Turn, fact: ContextUsageFact) -> Result<(), String> {
        let mut state = self.lock();
        turn.check(&state)?;
        self.append_locked(&mut state, &turn.id, fact)
    }

    /// Complete a turn that has no usage fact (including cancellation).
    pub fn finish_turn(&self, turn: &Turn) -> Result<(), String> {
        let mut state = self.lock();
        turn.check(&state)?;
        let path = self.path_for(&turn.id);
        if path.with_extension("turn").exists() {
            let merged = read_conversation_file(&path)
                .filter(|c| c.id == turn.id)
                .ok_or_else(|| "回合检查点无法读取".to_string())?;
            self.write_locked(&mut state, &merged)?;
        }
        Ok(())
    }

    pub fn append_context_usage(&self, id: &str, fact: ContextUsageFact) -> Result<(), String> {
        if !is_valid_id(id) {
            return Err(format!("非法的会话 ID：{id}"));
        }
        let mut state = self.lock();
        if state.turns.contains_key(id) {
            return Err("请使用回合写入".to_string());
        }
        self.append_locked(&mut state, id, fact)
    }

    fn append_locked(
        &self,
        state: &mut StoreState,
        id: &str,
        fact: ContextUsageFact,
    ) -> Result<(), String> {
        let mut stored = read_conversation_file(&self.path_for(id))
            .filter(|c| c.id == id)
            .ok_or_else(|| format!("会话不存在：{id}"))?;
        stored.context_usage.push(fact);
        self.write_locked(state, &stored)
    }

    pub fn load_context_usage(&self, id: &str) -> Option<Vec<ContextUsageFact>> {
        self.load(id).map(|stored| stored.context_usage)
    }

    pub fn delete(&self, id: &str) -> bool {
        if !is_valid_id(id) {
            return false;
        }
        let mut state = self.lock();
        if state.pending.remove(id).is_none() && fs::remove_file(self.path_for(id)).is_err() {
            return false;
        }
        state.turns.remove(id);
        let _ = fs::remove_file(self.path_for(id).with_extension("turn"));
        if let Some(index) = &mut state.index {
            if index.remove(id).is_some() {
                self.persist_index(index);
            }
        } else {
            // 首次访问列表前也不能把已删除会话的标题留在旧索引中。
            let _ = fs::remove_file(self.index_path());
        }
        true
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }
}

fn write_stored(path: &Path, stored: &Conversation<impl Serialize>) -> Result<(), String> {
    let encoded =
        serde_json::to_string(stored).map_err(|error| format!("序列化会话失败：{error}"))?;
    write_atomic(path, encoded.as_bytes())
        .map_err(|error| format!("保存会话失败 {}：{error}", path.display()))
}

/// 写临时文件后原子替换目标文件；Windows 上 `rename` 不能覆盖已存在文件，
/// 因此先备份旧文件再替换，失败时回滚旧文件，避免中途崩溃/失败丢失数据。
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp_path = path.with_extension(format!(
        "{}.tmp",
        path.extension().unwrap_or_default().to_string_lossy()
    ));
    fs::write(&tmp_path, bytes)?;
    match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            if !path.exists() {
                let _ = fs::remove_file(&tmp_path);
                return Err(first_error);
            }
            let backup_path = path.with_extension(format!(
                "{}.bak",
                path.extension().unwrap_or_default().to_string_lossy()
            ));
            let _ = fs::remove_file(&backup_path);
            fs::rename(path, &backup_path)?;
            match fs::rename(&tmp_path, path) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup_path);
                    Ok(())
                }
                Err(error) => {
                    let _ = fs::rename(&backup_path, path);
                    let _ = fs::remove_file(&tmp_path);
                    Err(error)
                }
            }
        }
    }
}

fn read_conversation_file(path: &Path) -> Option<Conversation> {
    let raw = fs::read(path).ok()?;
    let mut stored: Conversation = serde_json::from_slice(&raw).ok()?;
    agent_protocol::message::repair_tool_history(&mut stored.messages);
    if let Some(context) = &mut stored.compacted {
        if context.through > stored.messages.len() {
            return None;
        }
        // 在计算回合基线前移除旧版本只含元数据的助手占位和孤立工具项。
        // 修复后的窗口需要重新估算用量，完整聊天记录和历史用量仍保留。
        let original_len = context.replacement.len();
        context.replacement.retain(|m| {
            m.role != Role::Assistant
                || !m.content.is_empty()
                || !m.tool_calls.is_empty()
                || !m.media.is_empty()
                || m.reasoning_content.is_some()
        });
        agent_protocol::message::repair_tool_history(&mut context.replacement);
        if original_len != context.replacement.len() {
            context.usage_start = stored.context_usage.len();
        }
    }
    match fs::read(path.with_extension("turn")) {
        Ok(raw) => {
            let checkpoint: Checkpoint = serde_json::from_slice(&raw).ok()?;
            if checkpoint
                .base_updated_at_ms
                .is_some_and(|base| base != stored.updated_at_ms)
            {
                return Some(stored);
            }
            if checkpoint.base_count == stored.messages.len() {
                stored.updated_at_ms = checkpoint.updated_at_ms;
                stored.messages.extend(checkpoint.messages);
                agent_protocol::message::repair_tool_history(&mut stored.messages);
            } else if checkpoint.base_count > stored.messages.len() {
                return None;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    Some(stored)
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// 供 FFI 校验外部传入的会话 ID。
pub fn validate_id(id: &str) -> bool {
    is_valid_id(id)
}

/// 标题与 codex 一致：取首条用户消息原文（仅归一化空白，不截断、不做模型摘要）。
fn derive_title(messages: &[Message]) -> String {
    let title: String = messages
        .iter()
        .find(|message| {
            message.role == Role::User
                && message.context.kind == agent_protocol::ContextKind::Ordinary
        })
        .map(|message| {
            message
                .content
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    if title.trim().is_empty() {
        DEFAULT_TITLE.to_string()
    } else {
        title
    }
}

/// 界面可见消息数：用户消息与有正文的助手消息；工具调用/结果属于内部上下文，不计入。
fn display_message_count(messages: &[Message]) -> u32 {
    messages
        .iter()
        .filter(|message| {
            (message.role == Role::User
                && message.context.kind == agent_protocol::ContextKind::Ordinary)
                || (message.role == Role::Assistant && !message.content.trim().is_empty())
        })
        .count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "agent-history-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saves_lists_loads_and_deletes_conversations() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let first_id = store.new_conversation_id();
        let second_id = store.new_conversation_id();
        assert_ne!(first_id, second_id);

        let messages = vec![
            Message::user("你好  第一句\n换行"),
            Message::assistant("回答一"),
            Message::user("继续"),
            Message::assistant("回答二"),
        ];
        let saved = store.save_messages(&first_id, messages.clone()).unwrap();
        assert_eq!(saved.title, "你好 第一句 换行");
        store
            .save_messages(&second_id, vec![Message::user("另一个会话")])
            .unwrap();

        let summaries = store.list();
        assert_eq!(summaries.len(), 2);
        assert!(summaries.iter().any(|summary| summary.id == first_id));
        assert_eq!(summaries[0].id, second_id, "最近更新的会话排在前面");

        let loaded = store.load(&first_id).unwrap();
        assert_eq!(loaded.messages.len(), 4);
        assert_eq!(loaded.messages[1].content, "回答一");

        assert!(store.delete(&first_id));
        assert!(store.load(&first_id).is_none());
        assert!(!store.delete(&first_id));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_path_traversal_ids() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        assert!(
            store
                .save_messages("../evil", vec![Message::user("x")])
                .is_err()
        );
        assert!(store.load("../evil").is_none());
        assert!(!store.delete("../evil"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reserve_defers_persistence_until_first_message() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let conversation = store.reserve();
        assert_eq!(conversation.title, "新对话");
        assert!(conversation.messages.is_empty());
        assert!(store.is_pending(&conversation.id));
        assert!(
            !store.path_for(&conversation.id).exists(),
            "空白草稿会话不应落盘"
        );
        assert!(store.list().is_empty(), "空白草稿会话不应进入历史列表");
        assert!(store.load(&conversation.id).is_none());

        let saved = store
            .save_messages(
                &conversation.id,
                vec![Message::user("第一条消息"), Message::assistant("回答")],
            )
            .unwrap();
        assert_eq!(saved.title, "第一条消息");
        assert_eq!(saved.created_at_ms, conversation.created_at_ms);
        assert!(!store.is_pending(&conversation.id));
        assert!(store.path_for(&conversation.id).exists());
        let summaries = store.list();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].title, "第一条消息");
        assert_eq!(summaries[0].message_count, 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn title_is_full_first_user_message_without_truncation() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let long_message = "这是一个超过二十四个字符且不应该被截断的非常长的用户首条消息内容";
        let id = store.reserve().id;
        let saved = store
            .save_messages(&id, vec![Message::user(long_message)])
            .unwrap();
        assert_eq!(saved.title, long_message);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn preserves_created_at_when_updating() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let first = store.save_messages(&id, vec![Message::user("a")]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = store
            .save_messages(&id, vec![Message::user("a"), Message::assistant("b")])
            .unwrap();
        assert_eq!(first.created_at_ms, second.created_at_ms);
        assert!(second.updated_at_ms >= first.updated_at_ms);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn context_usage_facts_persist_and_survive_message_saves() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.reserve().id;
        let fact = ContextUsageFact {
            id: "context-usage-1".to_string(),
            parent_id: None,
            timestamp: 10,
            context_tokens: 120,
            budget: None,
            usage_by_category: UsageByCategory {
                system_prompt: 10,
                conversation: 50,
                tools: 60,
                mcp: 0,
                skills: 0,
                version: 1,
            },
        };
        assert!(
            store.append_context_usage(&id, fact.clone()).is_err(),
            "尚未物化的草稿会话不能追加 context-usage 事实"
        );
        store
            .save_messages(&id, vec![Message::user("你好")])
            .unwrap();
        store.append_context_usage(&id, fact.clone()).unwrap();
        assert_eq!(store.load_context_usage(&id), Some(vec![fact.clone()]));
        let saved = store
            .save_messages(&id, vec![Message::user("你好"), Message::assistant("回答")])
            .unwrap();
        assert_eq!(saved.context_usage, vec![fact.clone()]);
        assert_eq!(store.load(&id).unwrap().context_usage, vec![fact]);

        let leftovers: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp") || name.ends_with(".bak"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "原子写入后不得残留临时文件：{leftovers:?}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn old_metadata_only_entries_do_not_reach_the_next_request() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let transcript = vec![Message::user("question"), Message::assistant("answer")];
        store.save_messages(&id, transcript.clone()).unwrap();
        let (turn, _) = store.begin_turn(&id).unwrap();
        let retained = Message::user("keep");
        store
            .save_compaction(&turn, &[retained.clone(), Message::assistant("")])
            .unwrap();
        let path = store.path_for(&id);
        let mut saved: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        saved["compacted"]["replacement"][1]["context"] =
            serde_json::json!({"obsolete": {"data": "unused"}});
        saved["context_usage"] = serde_json::json!([ContextUsageFact {
            id: "old".into(),
            parent_id: None,
            timestamp: 1,
            context_tokens: 123,
            usage_by_category: UsageByCategory::default(),
            budget: None,
        }]);
        fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        drop(store);

        let store = ConversationStore::new(dir.clone()).unwrap();
        let (next, mut active) = store.begin_turn(&id).unwrap();
        assert_eq!(active, [retained]);
        assert!(next.initial_budget.is_none());
        let restored = store.load(&id).unwrap();
        assert_eq!(restored.messages, transcript);
        assert_eq!(restored.context_usage[0].context_tokens, 123);
        assert!(restored.current_usage().is_none());
        active.push(Message::user("next"));
        store.save_turn_snapshot(&next, &active).unwrap();
        assert_eq!(store.begin_turn(&id).unwrap().1, active);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn compacted_window_and_transcript_survive_checkpoints_and_restart() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let mut transcript = vec![Message::user("首条"), Message::assistant("旧回答")];
        store.save_messages(&id, transcript.clone()).unwrap();
        let mut fact = ContextUsageFact {
            id: "usage".into(),
            parent_id: None,
            timestamp: 1,
            context_tokens: 901,
            usage_by_category: UsageByCategory::default(),
            budget: Some(ContextBudgetSnapshot {
                active_tokens: 980,
                prefill_input_tokens: Some(901),
                message_count: 2,
            }),
        };
        store.append_context_usage(&id, fact.clone()).unwrap();
        let (turn, _) = store.begin_turn(&id).unwrap();
        assert_eq!(turn.initial_budget, fact.budget);
        let prompt = Message::user("新问题");
        transcript.push(prompt.clone());
        store.save_turn_snapshot(&turn, &transcript).unwrap();
        let mut active = vec![Message::user("摘要一"), prompt];
        store.save_compaction(&turn, &active).unwrap();
        assert!(store.load(&id).unwrap().current_usage().is_none());
        assert_eq!(store.list()[0].title, "首条");
        assert_eq!(store.list()[0].message_count, 3);
        let answer = Message::assistant("新回答");
        transcript.push(answer.clone());
        active.push(answer);
        store.save_turn_snapshot(&turn, &active).unwrap();
        assert_eq!(store.list()[0].message_count, 4);
        drop(store);

        let store = ConversationStore::new(dir.clone()).unwrap();
        assert_eq!(store.load(&id).unwrap().messages, transcript);
        let (resumed, loaded) = store.begin_turn(&id).unwrap();
        assert_eq!(loaded, active);
        assert!(resumed.initial_budget.is_none());
        assert!(store.save_compaction(&turn, &loaded).is_err());
        let newer = vec![Message::user("摘要二")];
        store.save_compaction(&resumed, &newer).unwrap();
        assert_eq!(store.load(&id).unwrap().messages, transcript);
        fact.budget.as_mut().unwrap().message_count = 1;
        store.append_turn_usage(&resumed, fact.clone()).unwrap();
        let (last, mut loaded) = store.begin_turn(&id).unwrap();
        assert_eq!(last.initial_budget, fact.budget);
        assert_eq!(loaded, newer);
        loaded.push(Message::user("中断前"));
        store.save_turn_snapshot(&last, &loaded).unwrap();
        let (next, restored) = store.begin_turn(&id).unwrap();
        assert_eq!(restored, loaded);
        assert_eq!(next.initial_budget, fact.budget);
        assert!(store.delete(&id));
        assert!(store.save_compaction(&next, &loaded).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_replacement_cannot_erase_a_summary_or_the_transcript() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let mut transcript = vec![Message::user("第一条"), Message::assistant("上一轮")];
        store.save_messages(&id, transcript.clone()).unwrap();
        let (turn, _) = store.begin_turn(&id).unwrap();
        let summary = Message::user("旧摘要");
        store
            .save_compaction(&turn, std::slice::from_ref(&summary))
            .unwrap();
        store
            .append_turn_usage(
                &turn,
                ContextUsageFact {
                    id: "usage".into(),
                    parent_id: None,
                    timestamp: 1,
                    context_tokens: 111,
                    usage_by_category: UsageByCategory::default(),
                    budget: None,
                },
            )
            .unwrap();
        assert!(store.save_compaction(&turn, &[]).is_err());
        assert!(store.save_turn_snapshot(&turn, &[]).is_err());
        store.finish_turn(&turn).unwrap();
        drop(store);

        let store = ConversationStore::new(dir.clone()).unwrap();
        let (next, mut active) = store.begin_turn(&id).unwrap();
        assert_eq!(active, [summary]);
        assert_eq!(next.initial_budget.unwrap().active_tokens, 111);
        assert_eq!(store.load_context_usage(&id).unwrap().len(), 1);
        assert_eq!(store.load(&id).unwrap().messages, transcript);
        active.push(Message::user("压缩后的问题"));
        store.save_turn_snapshot(&next, &active).unwrap();
        drop(store);

        let store = ConversationStore::new(dir.clone()).unwrap();
        let (next, restored) = store.begin_turn(&id).unwrap();
        assert_eq!(restored, active);
        active.push(Message::assistant("新回答"));
        store.save_turn_snapshot(&next, &active).unwrap();
        transcript.extend_from_slice(&active[1..]);
        let saved = store.save_turn(&next, active.clone()).unwrap();
        assert_eq!(saved.messages, transcript);
        assert_eq!(saved.into_active_messages(), active);
        assert_eq!(store.list()[0].message_count, 4);
        assert_eq!(store.list()[0].title, "第一条");
        assert!(
            store
                .save_turn(&next, vec![Message::user("错误前缀")])
                .is_err()
        );
        assert_eq!(store.load(&id).unwrap().messages, transcript);
        assert!(store.save_turn(&next, vec![]).is_err());
        assert_eq!(store.load(&id).unwrap().into_active_messages(), active);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn special_context_round_trips_without_changing_visible_history() {
        use agent_protocol::{ContextKind, ContextMetadata};

        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let mut agent = Message::user("待处理");
        agent.context.kind = ContextKind::Agent;
        agent.context.pending = true;
        let mut hook = Message::user("钩子");
        hook.context.kind = ContextKind::Hook;
        let mut pinned = Message::user("真实问题");
        pinned.context = ContextMetadata::pinned();
        let mut tool = Message::standalone_tool_output("workspace", "活动上下文");
        tool.context.kind = ContextKind::Additional;
        let transcript = vec![agent.clone(), hook, tool.clone(), pinned.clone()];
        store.save_messages(&id, transcript.clone()).unwrap();
        let (turn, _) = store.begin_turn(&id).unwrap();
        let retained = vec![agent, tool, pinned];
        store.save_compaction(&turn, &retained).unwrap();
        drop(store);
        let store = ConversationStore::new(dir.clone()).unwrap();
        assert_eq!(store.list()[0].title, "真实问题");
        assert_eq!(store.list()[0].message_count, 1);
        assert_eq!(store.load(&id).unwrap().messages, transcript);
        assert_eq!(store.begin_turn(&id).unwrap().1, retained);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn checkpoints_survive_restart_and_do_not_replay_after_compaction() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let path = store.path_for(&id);
        let checkpoint = path.with_extension("turn");
        store
            .save_messages(&id, vec![Message::user("x".repeat(200_000))])
            .unwrap();
        let old = fs::read(&path).unwrap();
        assert_eq!(store.list()[0].message_count, 1);
        let (turn, mut msgs) = store.begin_turn(&id).unwrap();
        msgs.push(Message::user("next"));
        store.save_turn_snapshot(&turn, &msgs).unwrap();
        msgs.push(Message::assistant("ok"));
        store.save_turn_snapshot(&turn, &msgs).unwrap();
        assert_eq!(fs::read(&path).unwrap(), old);
        let sidecar = fs::read(&checkpoint).unwrap();
        assert!(sidecar.len() < 1024);
        assert_eq!(store.list()[0].message_count, 3);
        drop(store);
        let store = ConversationStore::new(dir.clone()).unwrap();
        assert_eq!(store.list()[0].message_count, 3);
        let (second, loaded) = store.begin_turn(&id).unwrap();
        assert_eq!(loaded, msgs);
        assert!(!checkpoint.exists());
        fs::write(&checkpoint, sidecar).unwrap();
        assert_eq!(store.load(&id).unwrap().messages, msgs);
        store.finish_turn(&second).unwrap();
        assert!(!checkpoint.exists());
        let (third, mut loaded) = store.begin_turn(&id).unwrap();
        loaded.push(Message::user("last"));
        store.save_turn_snapshot(&third, &loaded).unwrap();
        assert!(store.delete(&id));
        assert!(!checkpoint.exists());
        assert!(store.finish_turn(&third).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_checkpoint_cannot_attach_to_a_replaced_base_of_equal_length() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let (turn, _) = store.begin_turn(&id).unwrap();
        let mut messages = vec![Message::user("old")];
        store.save_turn_snapshot(&turn, &messages).unwrap();
        messages.push(Message::assistant("obsolete"));
        store.save_turn_snapshot(&turn, &messages).unwrap();
        let checkpoint = store.path_for(&id).with_extension("turn");
        let old = fs::read(&checkpoint).unwrap();
        let mut replacement = vec![Message::user("replacement")];
        store.save_turn_snapshot(&turn, &replacement).unwrap();
        // 模拟主文件已替换，但进程在删除旧检查点之前中断。
        fs::write(&checkpoint, old).unwrap();
        assert_eq!(store.load(&id).unwrap().messages, replacement);
        replacement.push(Message::assistant("new"));
        store.save_turn_snapshot(&turn, &replacement).unwrap();
        let (new_turn, loaded) = store.begin_turn(&id).unwrap();
        assert_eq!(loaded, replacement);
        assert!(store.save_turn_snapshot(&turn, &messages).is_err());
        assert!(store.finish_turn(&turn).is_err());
        store.finish_turn(&new_turn).unwrap();
        assert_eq!(store.load(&id).unwrap().messages, replacement);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn first_snapshot_establishes_a_reusable_baseline() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.new_conversation_id();
        let path = store.path_for(&id);
        let (turn, mut messages) = store.begin_turn(&id).unwrap();
        messages.push(Message::user("first"));
        store.save_turn_snapshot(&turn, &messages).unwrap();
        let base = fs::read(&path).unwrap();
        messages.push(Message::assistant("second"));
        store.save_turn_snapshot(&turn, &messages).unwrap();
        assert_eq!(fs::read(&path).unwrap(), base);
        assert!(path.with_extension("turn").exists());
        assert_eq!(store.load(&id).unwrap().messages, messages);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_conversation_invalidates_old_turn_writes() {
        let dir = temp_dir();
        let store = ConversationStore::new(dir.clone()).unwrap();
        let id = store.reserve().id;
        let (first_turn, _) = store.begin_turn(&id).expect("预分配会话应能开始回合");
        store
            .save_turn(&first_turn, vec![Message::user("第一轮")])
            .unwrap();

        let (stale_turn, history) = store.begin_turn(&id).expect("已保存会话应能恢复");
        assert_eq!(history.len(), 1);
        assert!(store.delete(&id));
        assert!(
            store
                .save_turn(&stale_turn, vec![Message::user("迟到写入")])
                .is_err(),
            "删除后旧回合不能重新写入会话"
        );
        assert!(store.load(&id).is_none());
        let _ = fs::remove_dir_all(dir);
    }
}
