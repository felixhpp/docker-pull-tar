use crate::error::{AppError, AppResult};
use crate::models::MirrorPackageConfig;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

pub const CONFIG_FILE_NAME: &str = "mirror-packages.json";
pub const CONFIG_VERSION: u32 = 1;

pub fn default_config() -> MirrorPackageConfig {
    MirrorPackageConfig {
        version: CONFIG_VERSION,
        groups: Vec::new(),
    }
}

pub fn parse_config(content: &str) -> AppResult<MirrorPackageConfig> {
    let value: serde_json::Value = serde_json::from_str(content)
        .map_err(|e| AppError::Message(format!("配置文件格式错误：{e}")))?;
    if !value.is_object() {
        return Err(AppError::Message("配置文件格式错误：顶层必须是对象".into()));
    }
    match value.get("version") {
        Some(serde_json::Value::Number(n)) if n.as_u64() == Some(CONFIG_VERSION as u64) => {}
        Some(_) => {
            return Err(AppError::Message(format!(
                "配置文件格式错误：不支持的版本号，仅支持 {CONFIG_VERSION}"
            )))
        }
        None => return Err(AppError::Message("配置文件格式错误：缺少 version 字段".into())),
    }
    if !value.get("groups").is_some_and(|v| v.is_array()) {
        return Err(AppError::Message(
            "配置文件格式错误：groups 必须是数组".into(),
        ));
    }
    let config: MirrorPackageConfig =
        serde_json::from_value(value).map_err(|e| AppError::Message(format!("配置文件格式错误：{e}")))?;

    let mut seen_items = std::collections::HashSet::new();
    for group in &config.groups {
        for item in &group.items {
            if item.source == "custom" && item.registry.as_deref().unwrap_or("").trim().is_empty() {
                return Err(AppError::Message(
                    "配置文件格式错误：自定义仓库镜像缺少仓库地址".into(),
                ));
            }
            if !seen_items.insert(item.id.as_str()) {
                return Err(AppError::Message(format!(
                    "配置文件格式错误：存在重复的镜像 id「{}」",
                    item.id
                )));
            }
        }
    }
    Ok(config)
}

pub fn write_config_atomic(path: &Path, config: &MirrorPackageConfig) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_string_pretty(config)?;
    let seq = WRITE_SEQ.fetch_add(1, Ordering::SeqCst);
    let temp = path.with_extension(format!("json.{seq}.tmp"));
    fs::write(&temp, content)?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(())
}

pub fn load_config(path: &Path) -> AppResult<MirrorPackageConfig> {
    if !path.exists() {
        return Ok(default_config());
    }
    let content = fs::read_to_string(path)?;
    parse_config(&content)
}

pub fn export_config_to(from: &Path, to: &Path) -> AppResult<()> {
    let config = load_config(from)?;
    write_config_atomic(to, &config)
}

pub fn validate_import_file(path: &Path) -> AppResult<MirrorPackageConfig> {
    let content = fs::read_to_string(path)?;
    parse_config(&content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MirrorPackage, PackageGroup};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_config() -> MirrorPackageConfig {
        MirrorPackageConfig {
            version: 1,
            groups: vec![PackageGroup {
                id: "g-1".into(),
                name: "生产环境".into(),
                items: vec![MirrorPackage {
                    id: "i-1".into(),
                    name: "业务网关".into(),
                    image: "harbor.example.com/library/gateway".into(),
                    source: "custom".into(),
                    registry: Some("harbor.example.com".into()),
                    username: Some("robot$ci".into()),
                    password: Some("p@ss\"word\\".into()),
                    tag: "1.25.3".into(),
                    arch: "amd64".into(),
                }],
            }],
        }
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("dpt-test-{name}-{nonce}"))
    }

    #[test]
    fn serializes_and_parses_config_with_camel_case_fields() {
        let original = sample_config();
        let json = serde_json::to_string(&original).unwrap();
        assert!(json.contains("\"version\":1"));
        assert!(json.contains("\"groups\""));
        assert!(json.contains("\"outputDir\"") == false);

        let parsed = parse_config(&json).expect("合法配置应解析成功");
        assert_eq!(parsed, original);
    }

    #[test]
    fn parse_config_rejects_broken_json_with_specific_message() {
        let error = parse_config("{not json").expect_err("损坏 JSON 必须报错");
        let message = error.to_string();
        assert!(message.contains("配置文件格式错误"), "实际：{message}");
    }

    #[test]
    fn parse_config_rejects_unsupported_version() {
        let json = r#"{"version":2,"groups":[]}"#;
        let error = parse_config(json).expect_err("version != 1 必须报错");
        assert!(error.to_string().contains("配置文件格式错误"));
    }

    #[test]
    fn parse_config_rejects_missing_required_fields() {
        let json = r#"{"version":1,"groups":[{"id":"g","name":"组","items":[{"id":"i","name":"","source":"custom","tag":"latest","arch":"amd64"}]}]}"#;
        let error = parse_config(json).expect_err("条目缺 image 必须报错");
        assert!(error.to_string().contains("image"), "实际：{error}");
    }

    #[test]
    fn parse_config_accepts_empty_config() {
        let parsed = parse_config(r#"{"version":1,"groups":[]}"#).unwrap();
        assert_eq!(parsed, default_config());
    }

    #[test]
    fn atomic_write_creates_file_and_cleans_temp() {
        let dir = temp_path("atomic");
        let path = dir.join(CONFIG_FILE_NAME);
        let config = sample_config();

        write_config_atomic(&path, &config).expect("写入应成功");

        let content = fs::read_to_string(&path).expect("文件应存在");
        assert_eq!(parse_config(&content).unwrap(), config);
        let has_temp = fs::read_dir(&dir)
            .unwrap()
            .any(|entry| entry.unwrap().path().extension().and_then(|e| e.to_str()) == Some("tmp"));
        assert!(!has_temp, "不应残留临时文件");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn atomic_write_overwrites_existing_config() {
        let dir = temp_path("overwrite");
        let path = dir.join(CONFIG_FILE_NAME);
        write_config_atomic(&path, &default_config()).unwrap();
        let updated = sample_config();
        write_config_atomic(&path, &updated).unwrap();
        assert_eq!(parse_config(&fs::read_to_string(&path).unwrap()).unwrap(), updated);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn load_config_returns_default_when_file_missing() {
        let dir = temp_path("missing");
        let path = dir.join(CONFIG_FILE_NAME);
        assert_eq!(load_config(&path).unwrap(), default_config());
    }

    #[test]
    fn parse_config_rejects_custom_item_without_registry() {
        let json = r#"{"version":1,"groups":[{"id":"g","name":"组","items":[{"id":"i","name":"","image":"app","source":"custom","registry":"","tag":"latest","arch":"amd64"}]}]}"#;
        let error = parse_config(json).expect_err("custom 缺仓库地址必须报错");
        assert!(error.to_string().contains("仓库地址"), "实际：{error}");
    }

    #[test]
    fn parse_config_rejects_duplicate_item_ids() {
        let json = r#"{"version":1,"groups":[{"id":"g","name":"组","items":[{"id":"dup","name":"a","image":"a","source":"1ms","tag":"latest","arch":"amd64"},{"id":"dup","name":"b","image":"b","source":"1ms","tag":"latest","arch":"amd64"}]}]}"#;
        let error = parse_config(json).expect_err("重复条目 id 必须报错");
        assert!(error.to_string().contains("重复"), "实际：{error}");
    }

    #[test]
    fn validate_import_file_parses_without_writing_local() {
        let dir = temp_path("validate");
        let local = dir.join(CONFIG_FILE_NAME);
        let incoming = dir.join("incoming.json");
        let original = default_config();
        write_config_atomic(&local, &original).unwrap();
        let imported = sample_config();
        fs::write(&incoming, serde_json::to_string(&imported).unwrap()).unwrap();

        let preview = validate_import_file(&incoming).expect("合法文件应通过校验");
        assert_eq!(preview, imported);
        assert_eq!(parse_config(&fs::read_to_string(&local).unwrap()).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn export_config_writes_local_config_to_target() {
        let dir = temp_path("export");
        let local = dir.join(CONFIG_FILE_NAME);
        let target = dir.join("exported.json");
        let config = sample_config();
        write_config_atomic(&local, &config).unwrap();

        export_config_to(&local, &target).expect("导出应成功");

        assert_eq!(parse_config(&fs::read_to_string(&target).unwrap()).unwrap(), config);
        fs::remove_dir_all(dir).unwrap();
    }
}
