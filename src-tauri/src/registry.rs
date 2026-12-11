use crate::error::{AppError, AppResult};
use crate::progress::DownloadContext;
use base64::Engine;
use futures::StreamExt;
use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, Proxy, Response, StatusCode};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::RwLock;
use std::time::Duration;

const MANIFEST_ACCEPT: &str = "application/vnd.docker.distribution.manifest.v2+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json";
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_RETRIES: u32 = 8;

pub fn build_client(
    proxy_mode: &str,
    proxy_host: Option<&str>,
    proxy_user: Option<&str>,
    proxy_pass: Option<&str>,
    verify_ssl: bool,
) -> AppResult<Client> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(900))
        .connect_timeout(Duration::from_secs(30))
        .gzip(true)
        .danger_accept_invalid_certs(!verify_ssl);

    match proxy_mode {
        "custom" => {
            if let Some(host) = proxy_host {
                if !host.trim().is_empty() {
                    let mut proxy = Proxy::all(host)?;
                    if let Some(user) = proxy_user {
                        if !user.is_empty() {
                            proxy = proxy.basic_auth(user, proxy_pass.unwrap_or(""));
                        }
                    }
                    builder = builder.proxy(proxy);
                }
            }
        }
        "system" => {
            // reqwest 默认读取 HTTP_PROXY / HTTPS_PROXY 环境变量
        }
        _ => {
            builder = builder.no_proxy();
        }
    }

    Ok(builder.build()?)
}

fn split_challenge(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in value.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            ',' if !in_quotes => {
                if !current.trim().is_empty() {
                    parts.push(current.trim().to_string());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn parse_www_authenticate(value: &str) -> Option<(String, String)> {
    let mut realm = String::new();
    let mut service = String::new();
    let mut in_bearer = false;

    for part in split_challenge(value) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let lower = part.to_ascii_lowercase();
        if lower.starts_with("bearer ") || lower == "bearer" {
            in_bearer = true;
        } else if !part.contains('=') {
            in_bearer = false;
        }
        if !in_bearer {
            continue;
        }
        if let Some((key, val)) = part.split_once('=') {
            let key = key
                .trim()
                .split_whitespace()
                .last()
                .unwrap_or("")
                .to_ascii_lowercase();
            let val = val.trim().trim_matches('"');
            match key.as_str() {
                "realm" => realm = val.to_string(),
                "service" => service = val.to_string(),
                _ => {}
            }
        }
    }

    if realm.is_empty() {
        None
    } else {
        Some((realm, service))
    }
}

fn normalize_arch(arch: &str, variant: Option<&str>) -> String {
    if arch == "arm" {
        if let Some(variant) = variant {
            let variant = variant.trim().trim_start_matches('v');
            if !variant.is_empty() {
                return format!("armv{variant}");
            }
        }
    }
    arch.to_string()
}

pub fn platform_matches_arch(platform: &serde_json::Value, requested: &str) -> bool {
    if platform.get("os").and_then(|v| v.as_str()).unwrap_or("") != "linux" {
        return false;
    }
    let arch = platform.get("architecture").and_then(|v| v.as_str()).unwrap_or("");
    let variant = platform.get("variant").and_then(|v| v.as_str());
    normalize_arch(arch, variant) == requested
}

fn registry_base(registry: &str) -> String {
    let trimmed = registry.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

pub fn linux_architectures_from_manifest(manifest: &serde_json::Value) -> Vec<String> {
    let mut arches = Vec::new();
    if let Some(manifests) = manifest.get("manifests").and_then(|v| v.as_array()) {
        for entry in manifests {
            let platform = match entry.get("platform") {
                Some(value) => value,
                None => continue,
            };
            let os = platform
                .get("os")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if os != "linux" {
                continue;
            }
            let arch = platform
                .get("architecture")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if arch.is_empty() {
                continue;
            }
            let value = normalize_arch(arch, platform.get("variant").and_then(|v| v.as_str()));
            if !arches.contains(&value) {
                arches.push(value);
            }
        }
        return arches;
    }

    let os = manifest.get("os").and_then(|v| v.as_str()).unwrap_or("linux");
    let arch = manifest
        .get("architecture")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if os == "linux" && !arch.is_empty() {
        let value = normalize_arch(arch, manifest.get("variant").and_then(|v| v.as_str()));
        if !arches.contains(&value) {
            arches.push(value);
        }
    }
    arches
}

pub fn tags_from_body(body: &serde_json::Value) -> Vec<String> {
    let mut tags = Vec::new();
    if let Some(values) = body.get("tags").and_then(|v| v.as_array()) {
        for value in values {
            if let Some(tag) = value.as_str() {
                if !tag.is_empty() && !tags.contains(&tag.to_string()) {
                    tags.push(tag.to_string());
                }
            }
        }
    }
    tags
}

pub fn architecture_from_config(config: &serde_json::Value) -> Option<String> {
    let os = config.get("os").and_then(|v| v.as_str()).unwrap_or("linux");
    if os != "linux" {
        return None;
    }
    let arch = config.get("architecture").and_then(|v| v.as_str())?;
    if arch.is_empty() {
        return None;
    }
    Some(normalize_arch(
        arch,
        config.get("variant").and_then(|v| v.as_str()),
    ))
}

pub struct RegistryClient {
    client: Client,
    base: String,
    repository: String,
    username: Option<String>,
    password: Option<String>,
    auth_header: RwLock<Option<String>>,
}

impl RegistryClient {
    pub async fn new(
        client: Client,
        registry: &str,
        repository: &str,
        username: Option<&str>,
        password: Option<&str>,
    ) -> AppResult<Self> {
        let me = Self {
            client,
            base: registry_base(registry),
            repository: repository.to_string(),
            username: username.map(str::to_string),
            password: password.map(str::to_string),
            auth_header: RwLock::new(None),
        };
        me.authenticate().await?;
        Ok(me)
    }

    fn basic_auth_value(&self) -> Option<String> {
        let user = self.username.as_deref().unwrap_or("");
        if user.is_empty() {
            return None;
        }
        let pass = self.password.as_deref().unwrap_or("");
        let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        Some(format!("Basic {encoded}"))
    }

    fn set_auth_header(&self, value: String) {
        *self.auth_header.write().unwrap_or_else(|e| e.into_inner()) = Some(value);
    }

    fn auth_header(&self) -> Option<String> {
        self.auth_header
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    async fn request_bearer_token(&self, realm: &str, service: &str) -> AppResult<()> {
        let scope = format!("repository:{}:pull", self.repository);
        let mut request = self
            .client
            .get(realm)
            .query(&[("service", service.to_string()), ("scope", scope)]);
        if let Some(basic) = self.basic_auth_value() {
            request = request.header(header::AUTHORIZATION, basic.as_str());
        }
        for attempt in 0..3u32 {
            match request.try_clone().unwrap().send().await {
                Ok(response) => {
                    let response = response.error_for_status()?;
                    let body: serde_json::Value = response.json().await?;
                    if let Some(token) = body
                        .get("token")
                        .and_then(|v| v.as_str())
                        .or_else(|| body.get("access_token").and_then(|v| v.as_str()))
                    {
                        self.set_auth_header(format!("Bearer {token}"));
                        return Ok(());
                    }
                    return Err(AppError::Message("认证响应缺少 token".into()));
                }
                Err(e) => {
                    if attempt == 2 {
                        return Err(e.into());
                    }
                    tokio::time::sleep(Duration::from_secs(2_u64.pow(attempt))).await;
                }
            }
        }
        Ok(())
    }

    async fn authenticate(&self) -> AppResult<()> {
        let ping = format!("{}/v2/", self.base);
        let mut request = self.client.get(&ping);
        if let Some(basic) = self.basic_auth_value() {
            request = request.header(header::AUTHORIZATION, basic.as_str());
        }
        let response = request.send().await?;
        if response.status().is_success() {
            if let Some(basic) = self.basic_auth_value() {
                self.set_auth_header(basic);
            }
            return Ok(());
        }
        if response.status() != StatusCode::UNAUTHORIZED {
            return Err(AppError::Message(format!(
                "镜像仓库 /v2/ 探测失败: {}",
                response.status()
            )));
        }

        let challenge = response
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        if let Some((realm, service)) = parse_www_authenticate(&challenge) {
            self.request_bearer_token(&realm, &service).await?;
            return Ok(());
        }
        if let Some(basic) = self.basic_auth_value() {
            self.set_auth_header(basic);
            return Ok(());
        }

        Err(AppError::Message(format!(
            "私有仓库需要认证，请填写仓库用户名和密码/访问令牌（CNB 用户名为 cnb）；认证挑战: {challenge}"
        )))
    }

    async fn refresh_auth(&self, response: &Response) -> AppResult<()> {
        let challenge = response
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        if let Some((realm, service)) = parse_www_authenticate(&challenge) {
            self.request_bearer_token(&realm, &service).await?;
            return Ok(());
        }
        if let Some(basic) = self.basic_auth_value() {
            self.set_auth_header(basic);
            return Ok(());
        }
        Err(AppError::Message(
            "私有仓库需要认证，请在下载配置中填写仓库用户名和密码/访问令牌".into(),
        ))
    }

    fn headers(&self) -> AppResult<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT, HeaderValue::from_static(MANIFEST_ACCEPT));
        if let Some(value) = self.auth_header() {
            headers.insert(header::AUTHORIZATION, HeaderValue::from_str(&value)?);
        }
        Ok(headers)
    }

    pub async fn fetch_manifest(&self, reference: &str) -> AppResult<serde_json::Value> {
        let url = format!(
            "{}/v2/{}/manifests/{}",
            self.base, self.repository, reference
        );
        let mut response = self
            .client
            .get(&url)
            .headers(self.headers()?)
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh_auth(&response).await?;
            response = self
                .client
                .get(&url)
                .headers(self.headers()?)
                .send()
                .await?;
        }
        let response = response.error_for_status()?;
        Ok(response.json().await?)
    }

    pub async fn list_tags(&self) -> AppResult<Vec<String>> {
        let url = format!("{}/v2/{}/tags/list", self.base, self.repository);
        let mut response = self
            .client
            .get(&url)
            .headers(self.headers()?)
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh_auth(&response).await?;
            response = self
                .client
                .get(&url)
                .headers(self.headers()?)
                .send()
                .await?;
        }
        let body: serde_json::Value = response.error_for_status()?.json().await?;
        Ok(tags_from_body(&body))
    }

    async fn fetch_config(&self, digest: &str) -> AppResult<serde_json::Value> {
        let url = format!("{}/v2/{}/blobs/{}", self.base, self.repository, digest);
        let mut response = self
            .client
            .get(&url)
            .headers(self.headers()?)
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh_auth(&response).await?;
            response = self
                .client
                .get(&url)
                .headers(self.headers()?)
                .send()
                .await?;
        }
        Ok(response.error_for_status()?.json().await?)
    }

    pub async fn tag_architectures(&self, reference: &str) -> AppResult<Vec<String>> {
        let manifest = self.fetch_manifest(reference).await?;
        let arches = linux_architectures_from_manifest(&manifest);
        if !arches.is_empty() {
            return Ok(arches);
        }
        if let Some(digest) = manifest
            .get("config")
            .and_then(|config| config.get("digest"))
            .and_then(|value| value.as_str())
        {
            let config = self.fetch_config(digest).await?;
            if let Some(arch) = architecture_from_config(&config) {
                return Ok(vec![arch]);
            }
        }
        Ok(Vec::new())
    }

    pub async fn download_blob(
        &self,
        digest: &str,
        save_path: &Path,
        layer_id: &str,
        ctx: &DownloadContext,
    ) -> AppResult<()> {
        let url = format!("{}/v2/{}/blobs/{}", self.base, self.repository, digest);

        if let Some(parent) = save_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        for attempt in 0..MAX_RETRIES {
            if ctx.is_cancelled() {
                return Err(AppError::Cancelled);
            }

            let resume = if save_path.exists() {
                std::fs::metadata(save_path)?.len()
            } else {
                0
            };

            let result = self
                .stream_blob(&url, digest, save_path, layer_id, resume, ctx)
                .await;

            match result {
                Ok(()) => {
                    ctx.set_status(layer_id, crate::models::LayerStatus::Done);
                    return Ok(());
                }
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Err(e) => {
                    let _ = std::fs::remove_file(save_path);
                    if attempt + 1 == MAX_RETRIES {
                        return Err(e);
                    }
                    let delay = Duration::from_millis((150 * 2_u64.pow(attempt)).min(8000));
                    tokio::time::sleep(delay).await;
                }
            }
        }

        Err(AppError::Message("下载重试次数已耗尽".into()))
    }

    async fn stream_blob(
        &self,
        url: &str,
        digest: &str,
        save_path: &Path,
        layer_id: &str,
        resume: u64,
        ctx: &DownloadContext,
    ) -> AppResult<()> {
        let mut headers = self.headers()?;
        if resume > 0 {
            headers.insert(header::RANGE, HeaderValue::from_str(&format!("bytes={resume}-"))?);
        }

        let mut response = self.client.get(url).headers(headers).send().await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh_auth(&response).await?;
            let mut headers = self.headers()?;
            if resume > 0 {
                headers.insert(header::RANGE, HeaderValue::from_str(&format!("bytes={resume}-"))?);
            }
            response = self.client.get(url).headers(headers).send().await?;
        }
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            ctx.set_status(layer_id, crate::models::LayerStatus::Verifying);
            let actual = format!(
                "sha256:{}",
                hex::encode(file_sha256(&mut File::open(save_path)?)?)
            );
            if actual != digest {
                return Err(AppError::Checksum {
                    expected: digest.to_string(),
                    actual,
                });
            }
            ctx.set_status(layer_id, crate::models::LayerStatus::Done);
            return Ok(());
        }
        let status = response.status();
        let response = response.error_for_status()?;
        let mut resume = resume;
        if resume > 0 && status != StatusCode::PARTIAL_CONTENT {
            resume = 0;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .open(save_path)?;
        file.seek(SeekFrom::Start(resume))?;
        file.set_len(resume)?;

        let mut hasher = Sha256::new();
        if resume > 0 {
            let mut existing = File::open(save_path)?;
            let mut buffer = [0u8; CHUNK_SIZE];
            loop {
                let n = existing.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buffer[..n]);
            }
        }

        ctx.set_status(layer_id, crate::models::LayerStatus::Downloading);
        ctx.update(layer_id, resume, false);

        let mut position = resume;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if ctx.is_cancelled() {
                return Err(AppError::Cancelled);
            }
            let chunk = chunk?;
            file.write_all(&chunk)?;
            hasher.update(&chunk);
            position += chunk.len() as u64;
            ctx.update(layer_id, position, true);
        }
        file.flush()?;

        ctx.set_status(layer_id, crate::models::LayerStatus::Verifying);
        let actual = format!("sha256:{}", hex::encode(hasher.finalize()));
        if actual != digest {
            return Err(AppError::Checksum {
                expected: digest.to_string(),
                actual,
            });
        }
        Ok(())
    }
}

fn file_sha256(file: &mut File) -> io::Result<Vec<u8>> {
    let mut hasher = Sha256::new();
    io::copy(file, &mut hasher)?;
    Ok(hasher.finalize().to_vec())
}

#[cfg(test)]
mod tests {
    use super::parse_www_authenticate;

    #[test]
    fn parses_bearer_challenge_after_basic() {
        let header = "Basic realm=\"other\", Bearer realm=\"https://docker.cnb.cool/v2/auth\",service=\"docker.cnb.cool\",scope=\"repository:team/app:pull\"";
        let (realm, service) = parse_www_authenticate(header).expect("应解析出 Bearer 挑战");
        assert_eq!(realm, "https://docker.cnb.cool/v2/auth");
        assert_eq!(service, "docker.cnb.cool");
    }

    #[test]
    fn rejects_non_bearer_challenge() {
        assert_eq!(parse_www_authenticate("Basic realm=\"docker.cnb.cool\""), None);
    }

    #[test]
    fn extracts_deduped_linux_architectures_from_manifest_list() {
        let manifest = serde_json::json!({
            "manifests": [
                { "platform": { "os": "linux", "architecture": "amd64" } },
                { "platform": { "os": "linux", "architecture": "amd64" } },
                { "platform": { "os": "linux", "architecture": "arm64", "variant": "v8" } },
                { "platform": { "os": "windows", "architecture": "amd64" } }
            ]
        });
        let arches = super::linux_architectures_from_manifest(&manifest);
        assert_eq!(arches, vec!["amd64", "arm64"]);
    }

    #[test]
    fn reads_architecture_from_image_config() {
        let config = serde_json::json!({ "os": "linux", "architecture": "arm64", "variant": "v8" });
        assert_eq!(
            super::architecture_from_config(&config),
            Some("arm64".to_string())
        );
    }

    #[test]
    fn ignores_non_linux_image_config() {
        let config = serde_json::json!({ "os": "windows", "architecture": "amd64" });
        assert_eq!(super::architecture_from_config(&config), None);
    }

    #[test]
    fn parses_deduped_tags_from_registry_body() {
        let body = serde_json::json!({ "name": "team/app", "tags": ["v1", "latest", "v1"] });
        assert_eq!(
            super::tags_from_body(&body),
            vec!["v1".to_string(), "latest".to_string()]
        );
    }

    #[test]
    fn parses_bearer_challenge_with_comma_in_realm() {
        let header = "Bearer realm=\"https://auth.example.com/token?a=1,b=2\",service=\"example.com\"";
        let (realm, service) = parse_www_authenticate(header).expect("应解析出 Bearer 挑战");
        assert_eq!(realm, "https://auth.example.com/token?a=1,b=2");
        assert_eq!(service, "example.com");
    }

    #[test]
    fn normalizes_arm_variant_and_matches_platform() {
        let manifest = serde_json::json!({
            "manifests": [
                { "platform": { "os": "linux", "architecture": "arm", "variant": "v7" } }
            ]
        });
        assert_eq!(
            super::linux_architectures_from_manifest(&manifest),
            vec!["armv7".to_string()]
        );

        let platform = serde_json::json!({ "os": "linux", "architecture": "arm", "variant": "v7" });
        assert!(super::platform_matches_arch(&platform, "armv7"));
        assert!(!super::platform_matches_arch(&platform, "arm"));
    }

    #[test]
    fn registry_base_keeps_explicit_http_scheme() {
        assert_eq!(
            super::registry_base("127.0.0.1:5000"),
            "https://127.0.0.1:5000"
        );
        assert_eq!(
            super::registry_base("http://127.0.0.1:5000"),
            "http://127.0.0.1:5000"
        );
    }
}
