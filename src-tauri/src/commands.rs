use crate::config::{self, CONFIG_FILE_NAME};
use crate::error::{AppError, AppResult};
use crate::models::{
    DownloadRequest, ImageInspectRequest, LocalFile, MirrorPackageConfig, SearchResponse,
    SourcePreset,
};
use crate::packager::{self, LayerMeta};
use crate::progress::DownloadContext;
use crate::registry::{self, RegistryClient};
use crate::search;
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

pub struct AppState {
    tasks: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
        }
    }

    fn register(&self, id: String) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.tasks.lock().unwrap().insert(id, flag.clone());
        flag
    }

    fn cancel(&self, id: &str) {
        if let Some(flag) = self.tasks.lock().unwrap().get(id) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    fn remove(&self, id: &str) {
        self.tasks.lock().unwrap().remove(id);
    }
}

static TASK_SEQ: AtomicU64 = AtomicU64::new(0);

fn new_task_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    format!("task-{millis}-{}", TASK_SEQ.fetch_add(1, Ordering::SeqCst))
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn parse_reference(
    image: &str,
    tag: &str,
    source: &str,
    custom: Option<&str>,
) -> AppResult<(String, String, String)> {
    let mut repository = image.trim().to_string();
    let mut scheme = None;
    for prefix in ["https://", "http://"] {
        if let Some(rest) = repository.strip_prefix(prefix) {
            scheme = Some(prefix);
            repository = rest.to_string();
            break;
        }
    }
    let mut final_tag = tag.trim().to_string();
    if final_tag.is_empty() {
        final_tag = "latest".into();
    }
    if let Some(index) = repository.rfind(':') {
        if !repository[index + 1..].contains('/') {
            final_tag = repository[index + 1..].to_string();
            repository = repository[..index].to_string();
        }
    }

    let first = repository.split('/').next().unwrap_or("");
    if first.contains('.') || first.contains(':') || first == "localhost" {
        let remainder = repository[first.len() + 1..].to_string();
        if remainder.is_empty() {
            return Err(AppError::Message("镜像名称无效".into()));
        }
        let registry = match scheme {
            Some(prefix) => format!("{prefix}{first}"),
            None => first.to_string(),
        };
        return Ok((registry, remainder, final_tag));
    }

    let registry = search::registry_for(source, custom)?;
    let repository = if repository.contains('/') {
        repository
    } else {
        format!("library/{repository}")
    };
    let repository = match search::namespace_for(source) {
        Some(namespace) => format!("{namespace}/{repository}"),
        None => repository,
    };
    Ok((registry, repository, final_tag))
}

async fn build_inspect_remote(request: &ImageInspectRequest) -> AppResult<RegistryClient> {
    let (registry, repository, _) = parse_reference(
        &request.image,
        "",
        &request.source,
        request.registry.as_deref(),
    )?;
    let client = registry::build_client(
        &request.proxy_mode,
        request.proxy_host.as_deref(),
        request.proxy_user.as_deref(),
        request.proxy_pass.as_deref(),
        request.verify_ssl,
    )?;
    RegistryClient::new(
        client,
        &registry,
        &repository,
        request.username.as_deref(),
        request.password.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn list_image_tags(request: ImageInspectRequest) -> AppResult<Vec<String>> {
    let remote = build_inspect_remote(&request).await?;
    let tags = remote.list_tags().await?;
    if tags.is_empty() {
        return Err(AppError::Message("该镜像没有可用 Tag".into()));
    }
    Ok(tags)
}

#[tauri::command]
pub async fn list_tag_architectures(
    request: ImageInspectRequest,
    tag: String,
) -> AppResult<Vec<String>> {
    let tag = tag.trim();
    let tag = if tag.is_empty() { "latest" } else { tag };
    let remote = build_inspect_remote(&request).await?;
    let arches = remote.tag_architectures(tag).await?;
    if arches.is_empty() {
        return Err(AppError::Message(format!("Tag {tag} 没有可用的 linux 架构")));
    }
    Ok(arches)
}

pub async fn pull_image(ctx: &DownloadContext, request: &DownloadRequest) -> AppResult<String> {
    let (registry, repository, tag) = parse_reference(
        &request.image,
        &request.tag,
        &request.source,
        request.registry.as_deref(),
    )?;

    ctx.phase("auth", "正在连接镜像仓库");
    if ctx.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let client = registry::build_client(
        &request.proxy_mode,
        request.proxy_host.as_deref(),
        request.proxy_user.as_deref(),
        request.proxy_pass.as_deref(),
        request.verify_ssl,
    )?;
    let remote = RegistryClient::new(
        client,
        &registry,
        &repository,
        request.username.as_deref(),
        request.password.as_deref(),
    )
    .await?;

    ctx.phase("manifest", "正在读取镜像清单");
    if ctx.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let mut manifest = remote.fetch_manifest(&tag).await?;
    if manifest.get("manifests").is_some() {
        let digest = manifest["manifests"]
            .as_array()
            .and_then(|list| {
                list.iter()
                    .find(|entry| registry::platform_matches_arch(&entry["platform"], &request.arch))
            })
            .and_then(|entry| entry["digest"].as_str())
            .map(str::to_string)
            .ok_or_else(|| {
                AppError::Message(format!(
                    "镜像 {tag} 下没有 {} 架构的清单",
                    request.arch
                ))
            })?;
        manifest = remote.fetch_manifest(&digest).await?;
    }
    if ctx.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    let config_digest = manifest["config"]["digest"]
        .as_str()
        .ok_or_else(|| AppError::Message("清单缺少 config.digest".into()))?
        .to_string();
    let config_size = manifest["config"]["size"].as_u64().unwrap_or(0);
    let layers = manifest["layers"]
        .as_array()
        .cloned()
        .ok_or_else(|| AppError::Message("清单缺少 layers".into()))?;

    let safe_repo = repository.replace('/', "_");
    let image_dir = PathBuf::from(&request.output_dir)
        .join(format!("{safe_repo}_{tag}_{}_{}", request.arch, ctx.task_id))
        .join("layers");
    fs::create_dir_all(&image_dir)?;

    ctx.add_layer("__config__".into(), "Config".into(), config_size);
    let mut layer_metas = Vec::with_capacity(layers.len());
    let mut parent = String::new();
    for layer in &layers {
        if ctx.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let digest = layer["digest"].as_str().unwrap_or("");
        let fake_id = sha256_hex(&format!("{parent}\n{digest}\n"));
        let label: String = digest.chars().take(12).collect();
        ctx.add_layer(digest.to_string(), label, layer["size"].as_u64().unwrap_or(0));
        layer_metas.push(LayerMeta {
            fake_layer_id: fake_id.clone(),
            parent_layer_id: if parent.is_empty() {
                None
            } else {
                Some(parent.clone())
            },
        });
        parent = fake_id;
    }

    let mut jobs: Vec<(String, String, PathBuf)> = Vec::new();
    let config_name = config_digest.strip_prefix("sha256:").unwrap_or(&config_digest);
    jobs.push((
        config_digest.clone(),
        "__config__".into(),
        image_dir.join(format!("{config_name}.json")),
    ));
    for (layer, meta) in layers.iter().zip(layer_metas.iter()) {
        let digest = layer["digest"].as_str().unwrap_or("").to_string();
        jobs.push((
            digest.clone(),
            digest,
            image_dir.join(&meta.fake_layer_id).join("layer_gzip.tar"),
        ));
    }

    ctx.phase("download", "正在下载镜像层");
    let mut pending = futures::stream::iter(jobs.into_iter().map(|(digest, id, path)| {
        let remote = &remote;
        let context = ctx;
        async move { remote.download_blob(&digest, &path, &id, context).await }
    }))
    .buffer_unordered(8);

    while let Some(result) = pending.next().await {
        if ctx.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        result?;
    }

    ctx.phase("packaging", "正在打包镜像");
    if ctx.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let final_path = packager::create_image_tar(
        &image_dir,
        &repository,
        &tag,
        &request.arch,
        Path::new(&request.output_dir),
        &layer_metas,
        &config_digest,
        Some(ctx.cancel.as_ref()),
    )?;

    if let Some(parent_dir) = image_dir.parent() {
        let _ = fs::remove_dir_all(parent_dir);
    }

    Ok(final_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn source_presets() -> Vec<SourcePreset> {
    search::source_presets()
}

#[tauri::command]
pub async fn search_images(
    keyword: String,
    page: u32,
    proxy_mode: String,
    proxy_host: Option<String>,
    proxy_user: Option<String>,
    proxy_pass: Option<String>,
    verify_ssl: bool,
) -> AppResult<SearchResponse> {
    let client = registry::build_client(
        &proxy_mode,
        proxy_host.as_deref(),
        proxy_user.as_deref(),
        proxy_pass.as_deref(),
        verify_ssl,
    )?;
    search::search_images(&client, &keyword, page).await
}

#[tauri::command]
pub async fn get_tags(
    repository: String,
    proxy_mode: String,
    proxy_host: Option<String>,
    proxy_user: Option<String>,
    proxy_pass: Option<String>,
    verify_ssl: bool,
) -> AppResult<Vec<String>> {
    let client = registry::build_client(
        &proxy_mode,
        proxy_host.as_deref(),
        proxy_user.as_deref(),
        proxy_pass.as_deref(),
        verify_ssl,
    )?;
    search::get_tags(&client, &repository).await
}

#[tauri::command]
pub fn get_default_output_dir(app: AppHandle) -> AppResult<String> {
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| AppError::Message(e.to_string()))?;
    fs::create_dir_all(&dir)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub fn list_local_files(dir: String) -> AppResult<Vec<LocalFile>> {
    let root = PathBuf::from(dir);
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|v| v.to_str()) != Some("tar") {
            continue;
        }
        let metadata = entry.metadata()?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs().to_string())
            .unwrap_or_default();
        files.push(LocalFile {
            name: entry.file_name().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            size: metadata.len(),
            modified,
        });
    }
    files.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(files)
}

#[tauri::command]
pub fn delete_local_file(dir: String, path: String) -> AppResult<()> {
    let target = PathBuf::from(&path);
    if target.extension().and_then(|v| v.to_str()) != Some("tar") {
        return Err(AppError::Message("只能删除 .tar 文件".into()));
    }
    let root = fs::canonicalize(&dir)?;
    let parent = target
        .parent()
        .ok_or_else(|| AppError::Message("无效的路径".into()))?;
    if fs::canonicalize(parent)? != root {
        return Err(AppError::Message("只能删除输出目录内的文件".into()));
    }
    if target.exists() {
        fs::remove_file(target)?;
    }
    Ok(())
}

#[tauri::command]
pub fn reveal_path(path: String) -> AppResult<()> {
    let target = PathBuf::from(&path);
    let destination = if target.is_dir() {
        target
    } else {
        target
            .parent()
            .unwrap_or_else(|| Path::new("/"))
            .to_path_buf()
    };
    opener::open(destination).map_err(|e| AppError::Message(e.to_string()))
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DownloadRequest,
) -> AppResult<String> {
    let task_id = new_task_id();
    let cancel_flag = state.register(task_id.clone());
    let context = DownloadContext::new(app.clone(), task_id.clone(), cancel_flag);
    let owned_request = request.clone();
    let owned_id = task_id.clone();
    let owned_app = app.clone();

    tauri::async_runtime::spawn(async move {
        let outcome = pull_image(&context, &owned_request).await;
        match outcome {
            Ok(path) => context.done(&path),
            Err(AppError::Cancelled) => context.error("下载已取消"),
            Err(error) => context.error(&error.to_string()),
        }
        if let Some(state) = owned_app.try_state::<AppState>() {
            state.remove(&owned_id);
        }
    });

    Ok(task_id)
}

#[tauri::command]
pub fn cancel_download(state: State<'_, AppState>, task_id: String) {
    state.cancel(&task_id);
}

fn packages_config_path(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| AppError::Message(e.to_string()))?;
    Ok(dir.join(CONFIG_FILE_NAME))
}

#[tauri::command]
pub fn load_packages_config(app: AppHandle) -> AppResult<MirrorPackageConfig> {
    config::load_config(&packages_config_path(&app)?)
}

#[tauri::command]
pub fn save_packages_config(app: AppHandle, config: MirrorPackageConfig) -> AppResult<()> {
    config::write_config_atomic(&packages_config_path(&app)?, &config)
}

#[tauri::command]
pub fn export_packages_config(app: AppHandle, path: String) -> AppResult<()> {
    config::export_config_to(&packages_config_path(&app)?, &PathBuf::from(path))
}

#[tauri::command]
pub fn validate_import_packages_config(path: String) -> AppResult<MirrorPackageConfig> {
    config::validate_import_file(&PathBuf::from(path))
}

#[tauri::command]
pub fn import_packages_config(app: AppHandle, path: String) -> AppResult<MirrorPackageConfig> {
    let parsed = config::validate_import_file(&PathBuf::from(&path))?;
    let target = packages_config_path(&app)?;
    config::write_config_atomic(&target, &parsed)?;
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_layer_id_matches_python() {
        assert_eq!(
            sha256_hex("\nsha256:abc\n"),
            "01ebe1de0c4b1f0805f5cc87b446290ebdf98474ff1fb87fb218f29de4fc9a5f"
        );
    }

    #[test]
    fn parse_reference_variants() {
        let (registry, repository, tag) = parse_reference("nginx", "", "1ms", None).unwrap();
        assert_eq!(registry, "docker.1ms.run");
        assert_eq!(repository, "library/nginx");
        assert_eq!(tag, "latest");

        let (registry, repository, tag) =
            parse_reference("harbor.example.com/team/app:v1", "", "1ms", None).unwrap();
        assert_eq!(registry, "harbor.example.com");
        assert_eq!(repository, "team/app");
        assert_eq!(tag, "v1");

        let (registry, repository, tag) =
            parse_reference("app", "1.2", "custom", Some("harbor.test")).unwrap();
        assert_eq!(registry, "harbor.test");
        assert_eq!(repository, "library/app");
        assert_eq!(tag, "1.2");
    }

    #[test]
    fn parse_reference_keeps_explicit_http_scheme() {
        let (registry, repository, tag) =
            parse_reference("http://127.0.0.1:5000/team/app:v1", "", "custom", None).unwrap();
        assert_eq!(registry, "http://127.0.0.1:5000");
        assert_eq!(repository, "team/app");
        assert_eq!(tag, "v1");
    }

    #[test]
    fn parse_reference_huawei_source_adds_swr_namespace() {
        let (registry, repository, tag) =
            parse_reference("nginx", "", "huawei", None).unwrap();
        assert_eq!(registry, "swr.cn-north-4.myhuaweicloud.com");
        assert_eq!(repository, "ddn-k8s/docker.io/library/nginx");
        assert_eq!(tag, "latest");
    }

    #[test]
    fn parse_reference_huawei_source_keeps_explicit_namespace() {
        let (registry, repository, tag) =
            parse_reference("team/app", "v1", "huawei", None).unwrap();
        assert_eq!(registry, "swr.cn-north-4.myhuaweicloud.com");
        assert_eq!(repository, "ddn-k8s/docker.io/team/app");
        assert_eq!(tag, "v1");
    }
}
