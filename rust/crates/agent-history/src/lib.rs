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
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_usage: Vec<ContextUsageFact>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredConversation {
    id: String,
    title: String,
    created_at_ms: u64,
    updated_at_ms: u64,
    messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    context_usage: Vec<ContextUsageFact>,
}

/// 会话历史存储：根目录下每个会话一个 `{id}.json`。
#[derive(Debug)]
pub struct ConversationStore {
    root: PathBuf,
    counter: AtomicU64,
    ops: Mutex<()>,
    /// 已预分配但尚未产生任何消息的草稿会话（ID → 创建时间）；对齐 codex rollout
    /// 延迟物化：不落盘、不进入列表，首次保存消息时才写出文件。
    pending: Mutex<HashMap<String, u64>>,
}

impl ConversationStore {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&root)
            .map_err(|error| format!("创建会话目录失败 {}：{error}", root.display()))?;
        Ok(Self {
            root,
            counter: AtomicU64::new(0),
            ops: Mutex::new(()),
            pending: Mutex::new(HashMap::new()),
        })
    }

    /// 生成新的会话 ID（尚未落盘，首次保存消息时才创建文件）。
    pub fn new_conversation_id(&self) -> String {
        loop {
            let sequence = self.counter.fetch_add(1, Ordering::SeqCst);
            let id = format!("conv_{}_{}", now_millis(), sequence);
            if !self.path_for(&id).exists() {
                return id;
            }
        }
    }

    /// 预分配一个草稿会话：返回 ID 与空消息，不写盘、不出现在历史列表，
    /// 直到第一条消息保存时才物化（对齐 codex `RolloutRecorder` 的延迟落盘）。
    pub fn reserve(&self) -> Conversation {
        let id = self.new_conversation_id();
        let now = now_millis();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id.clone(), now);
        Conversation {
            id,
            title: DEFAULT_TITLE.to_string(),
            created_at_ms: now,
            updated_at_ms: now,
            messages: Vec::new(),
            context_usage: Vec::new(),
        }
    }

    /// 某个 ID 是否为尚未物化的草稿会话。
    pub fn is_pending(&self, id: &str) -> bool {
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains_key(id)
    }

    pub fn list(&self) -> Vec<ConversationSummary> {
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        let mut summaries = Vec::new();
        let Ok(entries) = fs::read_dir(&self.root) else {
            return summaries;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(conversation) = read_conversation_file(&path) else {
                continue;
            };
            summaries.push(ConversationSummary {
                id: conversation.id,
                title: conversation.title,
                updated_at_ms: conversation.updated_at_ms,
                message_count: display_message_count(&conversation.messages),
            });
        }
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
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        read_conversation_file(&self.path_for(id)).map(Conversation::from)
    }

    /// 用完整的会话消息替换保存（保留原创建时间，更新标题与更新时间）。
    pub fn save_messages(&self, id: &str, messages: Vec<Message>) -> Result<Conversation, String> {
        self.save_conversation(id, messages)
    }

    fn save_conversation(&self, id: &str, messages: Vec<Message>) -> Result<Conversation, String> {
        if !is_valid_id(id) {
            return Err(format!("非法的会话 ID：{id}"));
        }
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        let path = self.path_for(id);
        let now = now_millis();
        let existing = read_conversation_file(&path);
        let created_at_ms = existing
            .as_ref()
            .map(|conversation| conversation.created_at_ms)
            .or_else(|| {
                self.pending
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(id)
                    .copied()
            })
            .unwrap_or(now);
        let context_usage = existing
            .as_ref()
            .map(|conversation| conversation.context_usage.clone())
            .unwrap_or_default();
        let conversation = Conversation {
            id: id.to_string(),
            title: derive_title(&messages),
            created_at_ms,
            updated_at_ms: now,
            messages,
            context_usage,
        };
        let stored = StoredConversation {
            id: conversation.id.clone(),
            title: conversation.title.clone(),
            created_at_ms: conversation.created_at_ms,
            updated_at_ms: conversation.updated_at_ms,
            messages: conversation.messages.clone(),
            context_usage: conversation.context_usage.clone(),
        };
        write_stored(&path, &stored)?;
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(id);
        Ok(conversation)
    }

    /// 追加一条持久化的 context-usage 历史事实（对应 publishTurnUsageByCategory）。
    pub fn append_context_usage(&self, id: &str, fact: ContextUsageFact) -> Result<(), String> {
        if !is_valid_id(id) {
            return Err(format!("非法的会话 ID：{id}"));
        }
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        let path = self.path_for(id);
        let Some(mut stored) = read_conversation_file(&path) else {
            return Err(format!("会话不存在：{id}"));
        };
        stored.context_usage.push(fact);
        write_stored(&path, &stored)
    }

    /// 读取一个会话持久化的 context-usage 事实。
    pub fn load_context_usage(&self, id: &str) -> Option<Vec<ContextUsageFact>> {
        if !is_valid_id(id) {
            return None;
        }
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        read_conversation_file(&self.path_for(id)).map(|stored| stored.context_usage)
    }

    pub fn delete(&self, id: &str) -> bool {
        if !is_valid_id(id) {
            return false;
        }
        let _guard = self.ops.lock().unwrap_or_else(|error| error.into_inner());
        let was_pending = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(id)
            .is_some();
        let removed = fs::remove_file(self.path_for(id)).is_ok();
        was_pending || removed
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }
}

impl From<StoredConversation> for Conversation {
    fn from(stored: StoredConversation) -> Self {
        Self {
            id: stored.id,
            title: stored.title,
            created_at_ms: stored.created_at_ms,
            updated_at_ms: stored.updated_at_ms,
            messages: stored.messages,
            context_usage: stored.context_usage,
        }
    }
}

fn write_stored(path: &Path, stored: &StoredConversation) -> Result<(), String> {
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

fn read_conversation_file(path: &Path) -> Option<StoredConversation> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<StoredConversation>(&raw).ok()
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
}
