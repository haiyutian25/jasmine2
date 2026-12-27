//! 本地会话历史存储：每个会话一个 JSON 文件，支持新建会话 ID、列出、读取、保存与删除。
//!
//! 存储由 Rust 侧负责，Android 只通过 FFI 做展示与操作。

use agent_protocol::{Message, Role, now_millis};
use agent_usage::UsageByCategory;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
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
    generations: HashMap<String, u64>,
    index: Option<Index>,
}

/// 每次启动回合时分配。检查与写文件在同一把锁内，旧回合不能覆盖新回合或复活已删会话。
#[derive(Debug)]
pub struct Turn {
    id: String,
    generation: u64,
}

impl Turn {
    fn check(&self, state: &StoreState) -> Result<(), String> {
        if state.generations.get(&self.id) == Some(&self.generation) {
            Ok(())
        } else {
            Err("会话已删除或回合已过期".to_string())
        }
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
            if let Some(entry) = cached
                .remove(id)
                .filter(|e| e.summary.id == id && e.matches(&path))
            {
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
        let messages = if state.pending.contains_key(id) {
            Vec::new()
        } else {
            read_conversation_file(&self.path_for(id))
                .filter(|c| c.id == id)?
                .messages
        };
        let generation = self.counter.fetch_add(1, Ordering::SeqCst);
        state.generations.insert(id.to_owned(), generation);
        Some((
            Turn {
                id: id.to_owned(),
                generation,
            },
            messages,
        ))
    }

    /// 运行时只提交已配对的工具组。序列化时借用快照，避免每次落盘深拷贝全部消息。
    pub fn save_turn_snapshot(&self, turn: &Turn, messages: &[Message]) -> Result<(), String> {
        let mut state = self.lock();
        turn.check(&state)?;
        self.save_locked(&mut state, &turn.id, messages).map(|_| ())
    }

    pub fn save_turn(
        &self,
        turn: &Turn,
        mut messages: Vec<Message>,
    ) -> Result<Conversation, String> {
        let mut state = self.lock();
        turn.check(&state)?;
        agent_protocol::message::repair_tool_history(&mut messages);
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
        if state.generations.contains_key(id) {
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
        let now = now_millis();
        let (created_at_ms, context_usage) = if let Some(created) = state.pending.get(id) {
            (*created, Vec::new())
        } else {
            // 此处只复用创建时间和用量事实，跳过旧消息的分配与修复。
            let existing: Conversation<serde::de::IgnoredAny> = fs::read(&path)
                .ok()
                .and_then(|raw| {
                    serde_json::from_slice::<Conversation<serde::de::IgnoredAny>>(&raw).ok()
                })
                .filter(|c| c.id == id)
                .ok_or_else(|| format!("会话不存在或无法读取：{id}"))?;
            (existing.created_at_ms, existing.context_usage)
        };
        let conversation = Conversation {
            id: id.to_string(),
            title: derive_title(messages.as_ref()),
            created_at_ms,
            updated_at_ms: now,
            messages,
            context_usage,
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

    pub fn append_context_usage(&self, id: &str, fact: ContextUsageFact) -> Result<(), String> {
        if !is_valid_id(id) {
            return Err(format!("非法的会话 ID：{id}"));
        }
        let mut state = self.lock();
        if state.generations.contains_key(id) {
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
        state.generations.remove(id);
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
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, bytes)?;
    match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            if !path.exists() {
                let _ = fs::remove_file(&tmp_path);
                return Err(first_error);
            }
            let backup_path = path.with_extension("json.bak");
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
        .find(|message| message.role == Role::User)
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
            message.role == Role::User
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
