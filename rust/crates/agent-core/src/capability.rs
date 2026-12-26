/// 权限为声明式能力令牌：既支持精确匹配，也支持 `前缀:*` 通配（如 `net.domain:*`）。
pub fn capability_allows(granted: &str, required: &str) -> bool {
    if granted == required {
        return true;
    }
    if let Some(prefix) = granted.strip_suffix(":*") {
        return required
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(':'));
    }
    false
}

pub fn permissions_allow(permissions: &[String], required: &str) -> bool {
    permissions
        .iter()
        .any(|granted| capability_allows(granted, required))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_wildcard_matching() {
        assert!(capability_allows("fs.sandbox.read", "fs.sandbox.read"));
        assert!(!capability_allows("fs.sandbox.read", "fs.sandbox.write"));
        assert!(capability_allows("net.domain:*", "net.domain:example.com"));
        assert!(!capability_allows("net.domain:*", "net.domain"));
        assert!(!capability_allows("net.domain:*", "fs.sandbox.read"));
        assert!(!capability_allows("fs.sandbox.*", "fs.sandboxx:read"));
    }
}
