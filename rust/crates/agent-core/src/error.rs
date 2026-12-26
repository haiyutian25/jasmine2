use std::fmt;

/// 装配错误码：覆盖方案 4.4 的全部十一个错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorCode {
    ManifestInvalid,
    PresetInvalid,
    UnknownModule,
    DuplicateModule,
    FeatureNotEnabled,
    MissingDep,
    VersionMismatch,
    Conflict,
    Cycle,
    KindCardinality,
    ToolNameConflict,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::ManifestInvalid => "EMANIFESTINVALID",
            ErrorCode::PresetInvalid => "EPRESETINVALID",
            ErrorCode::UnknownModule => "EUNKNOWNMODULE",
            ErrorCode::DuplicateModule => "EDUPLICATEMODULE",
            ErrorCode::FeatureNotEnabled => "EFEATURENOT_ENABLED",
            ErrorCode::MissingDep => "EMISSINGDEP",
            ErrorCode::VersionMismatch => "EVERSIONMISMATCH",
            ErrorCode::Conflict => "E_CONFLICT",
            ErrorCode::Cycle => "E_CYCLE",
            ErrorCode::KindCardinality => "EKINDCARDINALITY",
            ErrorCode::ToolNameConflict => "ETOOLNAME_CONFLICT",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssemblyError {
    pub code: ErrorCode,
    pub module: Option<String>,
    pub path: Option<String>,
    pub reason: String,
}

impl AssemblyError {
    pub fn new(code: ErrorCode, reason: impl Into<String>) -> Self {
        Self {
            code,
            module: None,
            path: None,
            reason: reason.into(),
        }
    }

    pub fn with_module(mut self, module: impl Into<String>) -> Self {
        self.module = Some(module.into());
        self
    }

    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.code)?;
        if let Some(module) = &self.module {
            write!(f, " 模块 {module}")?;
        }
        if let Some(path) = &self.path {
            write!(f, "（{path}）")?;
        }
        write!(f, "：{}", self.reason)
    }
}

impl std::error::Error for AssemblyError {}
