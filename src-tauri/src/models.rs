use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub repository: String,
    pub stars: u64,
    pub pulls: u64,
    pub updated: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub items: Vec<SearchResult>,
    pub page: u32,
    pub total_pages: u32,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub image: String,
    pub tag: String,
    pub arch: String,
    pub source: String,
    pub registry: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub proxy_mode: String,
    pub proxy_host: Option<String>,
    pub proxy_user: Option<String>,
    pub proxy_pass: Option<String>,
    pub verify_ssl: bool,
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInspectRequest {
    pub image: String,
    pub source: String,
    pub registry: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub proxy_mode: String,
    pub proxy_host: Option<String>,
    pub proxy_user: Option<String>,
    pub proxy_pass: Option<String>,
    pub verify_ssl: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LayerStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "downloading")]
    Downloading,
    #[serde(rename = "verifying")]
    Verifying,
    #[serde(rename = "done")]
    Done,
    #[serde(rename = "error")]
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerProgress {
    pub id: String,
    pub label: String,
    pub total: u64,
    pub downloaded: u64,
    pub status: LayerStatus,
    pub speed: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub task_id: String,
    pub phase: String,
    pub message: String,
    pub layers: Vec<LayerProgress>,
    pub overall_percent: f64,
    pub speed: f64,
    pub final_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePreset {
    pub id: String,
    pub label: String,
    pub registry: String,
    pub namespace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPackage {
    pub id: String,
    pub name: String,
    pub image: String,
    pub source: String,
    pub registry: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub tag: String,
    pub arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackageGroup {
    pub id: String,
    pub name: String,
    pub items: Vec<MirrorPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPackageConfig {
    pub version: u32,
    pub groups: Vec<PackageGroup>,
}
