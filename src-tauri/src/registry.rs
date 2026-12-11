use crate::error::{AppError, AppResult};
use crate::progress::DownloadContext;
use futures::StreamExt;
use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, Proxy, StatusCode};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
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

fn parse_www_authenticate(value: &str) -> Option<(String, String)> {
    let mut scheme = value.split_whitespace();
    let kind = scheme.next()?.to_ascii_lowercase();
    if kind != "bearer" {
        return None;
    }
    let mut realm = String::new();
    let mut service = String::new();
    for part in value.split(',') {
        if let Some((key, val)) = part.split_once('=') {
            let val = val.trim().trim_matches('"');
            let key = key
                .trim()
                .split_whitespace()
                .last()
                .unwrap_or("")
                .to_ascii_lowercase();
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

pub struct RegistryClient {
    client: Client,
    registry: String,
    repository: String,
    auth_header: Option<String>,
}

impl RegistryClient {
    pub async fn new(client: Client, registry: &str, repository: &str, username: Option<&str>, password: Option<&str>) -> AppResult<Self> {
        let mut me = Self {
            client,
            registry: registry.to_string(),
            repository: repository.to_string(),
            auth_header: None,
        };
        me.authenticate(username, password).await?;
        Ok(me)
    }

    async fn authenticate(&mut self, username: Option<&str>, password: Option<&str>) -> AppResult<()> {
        let ping = format!("https://{}/v2/", self.registry);
        let resp = self.client.get(&ping).send().await?;
        if resp.status() != StatusCode::UNAUTHORIZED {
            return Ok(());
        }

        let challenge = resp
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        if let Some((realm, service)) = parse_www_authenticate(&challenge) {
            let scope = format!("repository:{}:pull", self.repository);
            let mut request = self.client.get(&realm).query(&[("service", service), ("scope", scope)]);
            if let (Some(u), Some(p)) = (username, password) {
                if !u.is_empty() {
                    request = request.basic_auth(u, Some(p));
                }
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
                            self.auth_header = Some(format!("Bearer {token}"));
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
        } else if let (Some(u), Some(p)) = (username, password) {
            if !u.is_empty() {
                use base64::Engine;
                let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
                self.auth_header = Some(format!("Basic {encoded}"));
                return Ok(());
            }
        }

        Err(AppError::Message(format!("不支持的认证方式: {challenge}")))
    }

    fn headers(&self) -> AppResult<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT, HeaderValue::from_static(MANIFEST_ACCEPT));
        if let Some(value) = &self.auth_header {
            headers.insert(header::AUTHORIZATION, HeaderValue::from_str(value)?);
        }
        Ok(headers)
    }

    pub async fn fetch_manifest(&self, reference: &str) -> AppResult<serde_json::Value> {
        let url = format!(
            "https://{}/v2/{}/manifests/{}",
            self.registry, self.repository, reference
        );
        let response = self
            .client
            .get(&url)
            .headers(self.headers()?)
            .send()
            .await?
            .error_for_status()?;
        Ok(response.json().await?)
    }

    pub async fn blob_size(&self, digest: &str) -> u64 {
        let url = format!(
            "https://{}/v2/{}/blobs/{}",
            self.registry, self.repository, digest
        );
        match self.client.head(&url).headers(self.headers().unwrap_or_default()).send().await {
            Ok(resp) => resp
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            Err(_) => 0,
        }
    }

    pub async fn download_blob(
        &self,
        digest: &str,
        save_path: &Path,
        layer_id: &str,
        ctx: &DownloadContext,
    ) -> AppResult<()> {
        let url = format!(
            "https://{}/v2/{}/blobs/{}",
            self.registry, self.repository, digest
        );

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

        let response = self.client.get(url).headers(headers).send().await?;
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
        let response = response.error_for_status()?;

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
