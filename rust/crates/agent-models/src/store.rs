//! 自定义模型 `models.json` 存储与读写。
//!
//! 对齐原始扩展 `LocalCustomModelCore` / `LocalCustomModelStoreImpl`：
//! - 默认位置：`~/.codebuddy/models.json`（产品为 workbuddy 时 `~/.workbuddy/models.json`）；
//! - 顶层结构 `{ "models": [...], "availableModels": [...] }`，其它顶层键原样保留；
//! - `list` / `save` / `delete` 的返回值为 `{ models, availableModels?, path }`，
//!   `models` 经 [`normalize_local_custom_model`] 规范化；
//! - 保存支持 `previousId`（重命名）与 `visible`（是否出现在 `availableModels`）。

use crate::model::{CustomModel, ModelConfigError, normalize_local_custom_model};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// 默认用户数据目录名（原始 `USER_DATA_DIR_NAME`）。
pub const USER_DATA_DIR_NAME: &str = ".codebuddy";
/// WorkBuddy 用户数据目录名（原始路径分支：产品名或 appName 含 workbuddy 时）。
pub const WORKBUDDY_USER_DATA_DIR_NAME: &str = ".workbuddy";
/// 自定义模型标签（原始 `MODEL_TAG_CUSTOM`）。
pub const MODEL_TAG_CUSTOM: &str = "custom";
/// 自定义本地模型 ID 前缀（原始 `CUSTOM_LOCAL_MODEL_PREFIX`）。
pub const CUSTOM_LOCAL_MODEL_PREFIX: &str = "custom-local:";

/// 存储操作错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelStoreError {
    /// 模型不合法（如缺少 id）。
    #[error("{0}")]
    InvalidModel(String),
    /// 文件读写错误。
    #[error("{0}")]
    Io(String),
    /// `models.json` 格式错误。
    #[error("Invalid models.json format")]
    InvalidFileFormat,
}

impl From<ModelConfigError> for ModelStoreError {
    fn from(error: ModelConfigError) -> Self {
        match error {
            ModelConfigError::InvalidModel(message) => Self::InvalidModel(message),
            ModelConfigError::Io(message) => Self::Io(message),
            ModelConfigError::InvalidFileFormat => Self::InvalidFileFormat,
        }
    }
}

/// 计算自定义模型文件路径：`home/{.codebuddy|.workbuddy}/models.json`。
pub fn local_custom_models_file_path(home: &Path, is_workbuddy: bool) -> PathBuf {
    home.join(if is_workbuddy {
        WORKBUDDY_USER_DATA_DIR_NAME
    } else {
        USER_DATA_DIR_NAME
    })
    .join("models.json")
}

/// 去掉自定义本地模型前缀 `custom-local:`（原始 `stripCustomLocalModelPrefix`）。
pub fn strip_custom_local_model_prefix(model: &str) -> &str {
    model
        .strip_prefix(CUSTOM_LOCAL_MODEL_PREFIX)
        .unwrap_or(model)
}

/// 磁盘上的 `models.json` 内容。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CustomModelsFile {
    pub models: Vec<Value>,
    pub available_models: Option<Vec<String>>,
    /// 顶层其它键原样保留。
    pub extra: BTreeMap<String, Value>,
}

impl CustomModelsFile {
    fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("models".to_string(), Value::Array(self.models.clone()));
        if let Some(available_models) = &self.available_models {
            map.insert(
                "availableModels".to_string(),
                Value::Array(
                    available_models
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
        }
        for (key, value) in &self.extra {
            map.insert(key.clone(), value.clone());
        }
        Value::Object(map)
    }

    fn from_json(value: &Value) -> Result<Self, ModelStoreError> {
        let Some(object) = value.as_object() else {
            return Err(ModelStoreError::InvalidFileFormat);
        };
        let mut file = Self::default();
        for (key, value) in object {
            match key.as_str() {
                "models" => {
                    file.models = value
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .filter(|item| {
                                    item.as_object().is_some_and(|object| {
                                        object.get("id").is_some_and(Value::is_string)
                                    })
                                })
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                }
                "availableModels" => {
                    file.available_models = value.as_array().map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    });
                }
                _ => {
                    file.extra.insert(key.clone(), value.clone());
                }
            }
        }
        Ok(file)
    }
}

/// 保存自定义模型请求（原始 `LocalCustomModelCore.save` 的参数）。
#[derive(Debug, Clone, PartialEq)]
pub struct SaveCustomModelRequest {
    /// 原始模型对象（按白名单规范化）。
    pub model: Value,
    /// 原模型 ID（重命名时用于替换旧条目与清理 `availableModels`）。
    pub previous_id: Option<String>,
    /// 是否出现在 `availableModels`；`Some(false)` 时移除。
    pub visible: Option<bool>,
}

/// `list` / `save` / `delete` 的返回结构。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCustomModels {
    pub models: Vec<CustomModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_models: Option<Vec<String>>,
    pub path: String,
}

/// 本地自定义模型存储（对应原始 `LocalCustomModelCore` + `LocalCustomModelStoreImpl`）。
#[derive(Debug, Clone)]
pub struct LocalCustomModelStore {
    file_path: PathBuf,
    /// 串行化读写，避免并发保存/读取时互相覆盖或读到半成品文件。
    ops: Arc<Mutex<()>>,
}

impl LocalCustomModelStore {
    pub fn new(file_path: impl Into<PathBuf>) -> Self {
        Self {
            file_path: file_path.into(),
            ops: Arc::new(Mutex::new(())),
        }
    }

    fn lock_ops(&self) -> std::sync::MutexGuard<'_, ()> {
        self.ops.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn path(&self) -> &Path {
        &self.file_path
    }

    pub fn path_string(&self) -> String {
        self.file_path.to_string_lossy().into_owned()
    }

    /// 文件不存在时创建目录与默认 `{"models": []}`（原始 `ensureLocalCustomModelsFile`）。
    pub fn ensure_file(&self) -> Result<(), ModelStoreError> {
        let _guard = self.lock_ops();
        if self.file_path.exists() {
            return Ok(());
        }
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(|error| ModelStoreError::Io(error.to_string()))?;
        }
        let default = CustomModelsFile::default();
        let text = serde_json::to_string_pretty(&default.to_json())
            .map_err(|error| ModelStoreError::Io(error.to_string()))?;
        write_file_atomic(&self.file_path, &text)
    }

    /// 列出规范化后的自定义模型；文件不存在时返回空列表。
    pub fn list(&self) -> Result<LocalCustomModels, ModelStoreError> {
        let _guard = self.lock_ops();
        let file = self.load_file()?;
        self.build_response(&file)
    }

    /// 按 ID 查找规范化后的自定义模型。
    pub fn find_model(&self, id: &str) -> Result<Option<CustomModel>, ModelStoreError> {
        let _guard = self.lock_ops();
        let file = self.load_file()?;
        let Some(raw) = file
            .models
            .iter()
            .find(|model| model.get("id").and_then(Value::as_str) == Some(id))
        else {
            return Ok(None);
        };
        let model = normalize_local_custom_model(raw)?;
        Ok(Some(model))
    }

    /// 保存（新增或覆盖）一个自定义模型。
    pub fn save(
        &self,
        request: SaveCustomModelRequest,
    ) -> Result<LocalCustomModels, ModelStoreError> {
        let _guard = self.lock_ops();
        let trimmed_id = request
            .model
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if trimmed_id.is_empty() {
            return Err(ModelStoreError::InvalidModel(
                "Model id is required".to_string(),
            ));
        }
        let normalized = normalize_local_custom_model(&request.model)?;
        let normalized_id = normalized.id.clone();
        let previous_id = request
            .previous_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let renamed = previous_id.filter(|previous| *previous != normalized_id);

        let mut file = self.load_file()?;
        let mut models = models_of(&file.models);
        if let Some(previous) = renamed {
            models.retain(|model| model.get("id").and_then(Value::as_str) != Some(previous));
        }
        let normalized_value = serde_json::to_value(&normalized)
            .map_err(|error| ModelStoreError::Io(error.to_string()))?;
        if let Some(index) = models
            .iter()
            .position(|model| model.get("id").and_then(Value::as_str) == Some(&normalized_id))
        {
            models[index] = normalized_value;
        } else {
            models.push(normalized_value);
        }
        file.models = models;

        if let Some(available) = file.available_models.as_mut() {
            if let Some(previous) = renamed {
                available.retain(|id| id != previous);
            }
            if request.visible != Some(false) && !available.contains(&normalized_id) {
                available.push(normalized_id.clone());
            }
            if request.visible == Some(false) {
                available.retain(|id| *id != normalized_id);
            }
        }
        self.persist_file(&file)?;
        self.build_response(&file)
    }

    /// 删除一个自定义模型。
    pub fn delete(&self, id: &str) -> Result<LocalCustomModels, ModelStoreError> {
        let _guard = self.lock_ops();
        let id = id.trim();
        if id.is_empty() {
            return Err(ModelStoreError::InvalidModel(
                "Model id is required".to_string(),
            ));
        }
        let mut file = self.load_file()?;
        file.models = models_of(&file.models)
            .into_iter()
            .filter(|model| model.get("id").and_then(Value::as_str) != Some(id))
            .collect();
        if let Some(available) = file.available_models.as_mut() {
            available.retain(|item| item != id);
        }
        self.persist_file(&file)?;
        self.build_response(&file)
    }

    fn build_response(
        &self,
        file: &CustomModelsFile,
    ) -> Result<LocalCustomModels, ModelStoreError> {
        let mut models = Vec::with_capacity(file.models.len());
        for raw in &file.models {
            models.push(normalize_local_custom_model(raw)?);
        }
        Ok(LocalCustomModels {
            models,
            available_models: file.available_models.clone(),
            path: self.path_string(),
        })
    }

    fn load_file(&self) -> Result<CustomModelsFile, ModelStoreError> {
        let text = match fs::read_to_string(&self.file_path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(CustomModelsFile::default());
            }
            Err(error) => return Err(ModelStoreError::Io(error.to_string())),
        };
        if text.trim().is_empty() {
            return Ok(CustomModelsFile::default());
        }
        let value: Value =
            serde_json::from_str(&text).map_err(|_| ModelStoreError::InvalidFileFormat)?;
        if !value.is_object() {
            return Err(ModelStoreError::InvalidFileFormat);
        }
        CustomModelsFile::from_json(&value)
    }

    fn persist_file(&self, file: &CustomModelsFile) -> Result<(), ModelStoreError> {
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(|error| ModelStoreError::Io(error.to_string()))?;
        }
        let text = serde_json::to_string_pretty(&file.to_json())
            .map_err(|error| ModelStoreError::Io(error.to_string()))?;
        write_file_atomic(&self.file_path, &text)
    }
}

/// 写临时文件后原子替换目标文件；Windows 上 `rename` 不能覆盖已存在文件，
/// 因此先备份旧文件再替换，失败时回滚旧文件。
fn write_file_atomic(path: &Path, text: &str) -> Result<(), ModelStoreError> {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "models.json".to_string());
    let tmp_path = path.with_file_name(format!("{file_name}.tmp"));
    let backup_path = path.with_file_name(format!("{file_name}.bak"));
    fs::write(&tmp_path, text).map_err(|error| ModelStoreError::Io(error.to_string()))?;
    match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            if !path.exists() {
                let _ = fs::remove_file(&tmp_path);
                return Err(ModelStoreError::Io(first_error.to_string()));
            }
            let _ = fs::remove_file(&backup_path);
            fs::rename(path, &backup_path)
                .map_err(|error| ModelStoreError::Io(error.to_string()))?;
            match fs::rename(&tmp_path, path) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup_path);
                    Ok(())
                }
                Err(error) => {
                    let _ = fs::rename(&backup_path, path);
                    let _ = fs::remove_file(&tmp_path);
                    Err(ModelStoreError::Io(error.to_string()))
                }
            }
        }
    }
}

fn models_of(raw: &[Value]) -> Vec<Value> {
    raw.iter()
        .filter(|model| {
            model
                .as_object()
                .is_some_and(|object| object.get("id").is_some_and(Value::is_string))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "agent-models-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn path_helpers_match_original() {
        let home = Path::new("/home/tester");
        assert_eq!(
            local_custom_models_file_path(home, false),
            home.join(".codebuddy").join("models.json")
        );
        assert_eq!(
            local_custom_models_file_path(home, true),
            home.join(".workbuddy").join("models.json")
        );
        assert_eq!(strip_custom_local_model_prefix("custom-local:abc"), "abc");
        assert_eq!(strip_custom_local_model_prefix("abc"), "abc");
    }

    #[test]
    fn list_missing_file_returns_empty_without_creating() {
        let dir = temp_dir("missing");
        let store = LocalCustomModelStore::new(dir.join("models.json"));
        let response = store.list().unwrap();
        assert!(response.models.is_empty());
        assert_eq!(response.available_models, None);
        assert_eq!(response.path, store.path_string());
        assert!(!dir.join("models.json").exists());
    }

    #[test]
    fn ensure_file_creates_default_models_array() {
        let dir = temp_dir("ensure");
        let store = LocalCustomModelStore::new(dir.join("nested").join("models.json"));
        store.ensure_file().unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value, json!({"models": []}));
        assert!(store.list().unwrap().models.is_empty());
    }

    #[test]
    fn save_list_find_and_delete_round_trip() {
        let dir = temp_dir("roundtrip");
        let store = LocalCustomModelStore::new(dir.join("models.json"));
        let saved = store
            .save(SaveCustomModelRequest {
                model: json!({
                    "id": "  my-model ",
                    "name": " My Model ",
                    "url": " https://gateway.example.com/v1 ",
                    "apiKey": "sk-1",
                    "maxInputTokens": 128000,
                    "maxOutputTokens": 8192,
                    "temperature": 0.7,
                    "supportsToolCall": true,
                    "supportsImages": false,
                    "supportsReasoning": true,
                    "onlyReasoning": false,
                    "reasoning": {"defaultEffort": "high", "supportedEfforts": ["low", "high"]},
                    "contextWindow": {"supportedLengths": [32000, 128000], "defaultLength": 128000},
                    "unknown": "dropped"
                }),
                previous_id: None,
                visible: None,
            })
            .unwrap();
        assert_eq!(saved.models.len(), 1);
        let model = &saved.models[0];
        assert_eq!(model.id, "my-model");
        assert_eq!(model.name.as_deref(), Some("My Model"));
        assert_eq!(model.max_input_tokens, Some(128000));
        assert_eq!(model.max_output_tokens, Some(8192));
        assert_eq!(model.temperature, Some(0.7));
        assert_eq!(model.supports_tool_call, Some(true));
        assert_eq!(model.supports_images, Some(false));
        assert_eq!(model.supports_reasoning, Some(true));
        assert_eq!(model.only_reasoning, Some(false));
        assert_eq!(model.reasoning.as_ref().unwrap()["defaultEffort"], "high");
        assert_eq!(
            model.context_window.as_ref().unwrap().supported_lengths,
            vec![32000, 128000]
        );
        let listed = store.list().unwrap();
        assert_eq!(listed.models, saved.models);
        let found = store.find_model("my-model").unwrap().unwrap();
        assert_eq!(found.id, "my-model");
        assert!(store.find_model("missing").unwrap().is_none());

        let deleted = store.delete("my-model").unwrap();
        assert!(deleted.models.is_empty());
        assert!(store.list().unwrap().models.is_empty());
    }

    #[test]
    fn save_rename_and_visible_manage_available_models_and_preserve_extra_keys() {
        let dir = temp_dir("available");
        let path = dir.join("models.json");
        fs::write(
            &path,
            r#"{"models":[],"availableModels":["old","other"],"extraKey":123}"#,
        )
        .unwrap();
        let store = LocalCustomModelStore::new(&path);
        let response = store
            .save(SaveCustomModelRequest {
                model: json!({"id": "new", "temperature": 1}),
                previous_id: Some("old".to_string()),
                visible: Some(true),
            })
            .unwrap();
        assert_eq!(
            response.available_models,
            Some(vec!["other".to_string(), "new".to_string()])
        );
        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["extraKey"], 123);
        assert_eq!(raw["models"][0]["id"], "new");

        // visible=false 从 availableModels 移除。
        let response = store
            .save(SaveCustomModelRequest {
                model: json!({"id": "new"}),
                previous_id: None,
                visible: Some(false),
            })
            .unwrap();
        assert_eq!(response.available_models, Some(vec!["other".to_string()]));

        // 删除同时清理 availableModels。
        store.delete("other").unwrap();
        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["availableModels"], json!([]));
    }

    #[test]
    fn rejects_empty_model_id_and_invalid_file_format() {
        let dir = temp_dir("errors");
        let store = LocalCustomModelStore::new(dir.join("models.json"));
        let error = store
            .save(SaveCustomModelRequest {
                model: json!({"id": "   "}),
                previous_id: None,
                visible: None,
            })
            .unwrap_err();
        assert_eq!(error.to_string(), "Model id is required");
        let error = store.delete("  ").unwrap_err();
        assert_eq!(error.to_string(), "Model id is required");

        fs::write(store.path(), "not json").unwrap();
        assert_eq!(
            store.list().unwrap_err().to_string(),
            "Invalid models.json format"
        );
        fs::write(store.path(), "[]").unwrap();
        assert_eq!(
            store.list().unwrap_err().to_string(),
            "Invalid models.json format"
        );
    }

    #[test]
    fn load_ignores_invalid_entries_and_missing_available_models() {
        let dir = temp_dir("lenient");
        let store = LocalCustomModelStore::new(dir.join("models.json"));
        fs::write(
            store.path(),
            r#"{"models":[{"id":"ok","temperature":2},{"id":5},null,"x",{"name":"no-id"}]}"#,
        )
        .unwrap();
        let response = store.list().unwrap();
        assert_eq!(response.models.len(), 1);
        assert_eq!(response.models[0].id, "ok");
        assert_eq!(response.available_models, None);
    }

    #[test]
    fn saves_are_atomic_and_leave_no_temp_files() {
        let dir = temp_dir("atomic");
        let path = dir.join("models.json");
        let store = LocalCustomModelStore::new(&path);
        for index in 0..3 {
            store
                .save(SaveCustomModelRequest {
                    model: json!({"id": format!("m{index}"), "name": "n"}),
                    previous_id: None,
                    visible: None,
                })
                .unwrap();
        }
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["models.json".to_string()]);
        let loaded = store.list().unwrap();
        assert_eq!(loaded.models.len(), 3);
        let cloned = store.clone();
        cloned
            .save(SaveCustomModelRequest {
                model: json!({"id": "m3"}),
                previous_id: None,
                visible: Some(true),
            })
            .unwrap();
        assert_eq!(store.list().unwrap().models.len(), 4);
    }
}
