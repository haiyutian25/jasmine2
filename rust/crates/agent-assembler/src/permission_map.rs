//! 权限映射表与 Android manifest 权限声明片段生成（纯函数，供构建脚本调用）。

use std::collections::{BTreeMap, BTreeSet};

/// 解析映射表：`[map]` 中声明式权限 → Android 系统权限数组。
pub fn parse_permission_map(text: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let value: toml::Value = text
        .parse()
        .map_err(|error| format!("权限映射表 TOML 语法错误：{error}"))?;
    let map = value
        .get("map")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "权限映射表缺少 [map]".to_string())?;
    let mut result = BTreeMap::new();
    for (declarative, android) in map {
        let items = android
            .as_array()
            .ok_or_else(|| format!("权限映射 {declarative} 必须是字符串数组"))?;
        let mut permissions = Vec::new();
        for item in items {
            let name = item
                .as_str()
                .ok_or_else(|| format!("权限映射 {declarative} 的元素必须是字符串"))?;
            permissions.push(name.to_string());
        }
        result.insert(declarative.clone(), permissions);
    }
    Ok(result)
}

/// 解析产物权限集合对应的 Android 系统权限（去重、按字典序）；缺失映射返回错误。
pub fn resolve_android_permissions(
    declarative_permissions: &[String],
    map: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<String>, String> {
    let mut resolved = BTreeSet::new();
    for permission in declarative_permissions {
        let mapped = map.get(permission).or_else(|| {
            permission
                .rsplit_once(':')
                .and_then(|(prefix, _)| map.get(&format!("{prefix}:*")))
                .or_else(|| map.get("*"))
        });
        let Some(mapped) = mapped else {
            return Err(format!(
                "声明式权限 {permission} 缺少 Android 系统权限映射，请同步更新 permission-map.toml"
            ));
        };
        for android in mapped {
            resolved.insert(android.clone());
        }
    }
    Ok(resolved.into_iter().collect())
}

/// 渲染 Android manifest 权限声明片段（由 AGP 作为 manifest 源合并）。
pub fn render_permission_manifest(android_permissions: &[String]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- 由 agent-ffi 构建脚本依据 permission-map.toml 与装配产物权限生成，请勿手工编辑 -->\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n",
    );
    for permission in android_permissions {
        xml.push_str(&format!(
            "    <uses-permission android:name=\"{permission}\" />\n"
        ));
    }
    xml.push_str("</manifest>\n");
    xml
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = r#"
[map]
"fs.sandbox.read" = []
"fs.sandbox.write" = []
"net.domain:*" = ["android.permission.INTERNET"]
"#;

    #[test]
    fn maps_artifact_permissions_to_manifest_fragment() {
        let map = parse_permission_map(MAP).unwrap();
        let empty = resolve_android_permissions(&["fs.sandbox.read".to_string()], &map).unwrap();
        assert!(empty.is_empty());
        let fragment = render_permission_manifest(&empty);
        assert!(!fragment.contains("uses-permission"));

        let mapped = resolve_android_permissions(
            &["fs.sandbox.read".to_string(), "net.domain:*".to_string()],
            &map,
        )
        .unwrap();
        assert_eq!(mapped, vec!["android.permission.INTERNET".to_string()]);
        let fragment = render_permission_manifest(&mapped);
        assert!(
            fragment.contains("<uses-permission android:name=\"android.permission.INTERNET\" />")
        );
    }

    #[test]
    fn concrete_domain_permission_uses_wildcard_mapping() {
        let map = parse_permission_map(MAP).unwrap();
        let mapped =
            resolve_android_permissions(&["net.domain:api.example.com".to_string()], &map).unwrap();
        assert_eq!(mapped, vec!["android.permission.INTERNET".to_string()]);
    }

    #[test]
    fn missing_mapping_is_an_error() {
        let map = parse_permission_map(MAP).unwrap();
        let error =
            resolve_android_permissions(&["fs.sandbox.execute".to_string()], &map).unwrap_err();
        assert!(error.contains("缺少 Android 系统权限映射"));
    }
}
