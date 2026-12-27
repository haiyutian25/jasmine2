//! 公共类型与接口：模块清单、产物、规范化 JSON、Schema 校验、权限匹配与工具抽象。

pub mod artifact;
pub mod cancel;
pub mod capability;
pub mod error;
pub mod json;
pub mod manifest;
pub mod schema;
pub mod tool;

pub use artifact::{
    Artifact, FORMAT_VERSION, LoopDeclaration, ModelDeclaration, ModuleRef, PromptPack,
    RuntimeContract,
};
pub use cancel::CancelToken;
pub use capability::{capability_allows, permissions_allow};
pub use error::{AssemblyError, ErrorCode};
pub use json::{Json, JsonError};
pub use manifest::{
    Dependency, LoopConfig, Manifest, ModelConfig, ModuleKind, PromptFragment, PromptSection,
    ToolPolicy, ToolSpec,
};
pub use schema::{validate_instance, validate_schema};
pub use tool::{ToolCall, ToolContext, ToolError, ToolHandler, ToolOutput};
