use crate::error::{AppResult, AppError};
use crate::models::{SearchResponse, SearchResult, SourcePreset};
use reqwest::Client;

const API_BASE: &str = "https://1ms.run/api/v1/registry";
const PAGE_SIZE: u32 = 20;

pub fn source_presets() -> Vec<SourcePreset> {
    vec![
        SourcePreset {
            id: "official".into(),
            label: "Docker Hub 官方".into(),
            registry: "registry-1.docker.io".into(),
            namespace: None,
        },
        SourcePreset {
            id: "1ms".into(),
            label: "1ms 加速源".into(),
            registry: "docker.1ms.run".into(),
            namespace: None,
        },
        SourcePreset {
            id: "cnb".into(),
            label: "CNB 镜像源".into(),
            registry: "docker.cnb.cool".into(),
            namespace: None,
        },
        SourcePreset {
            id: "huawei".into(),
            label: "华为云 SWR".into(),
            registry: "swr.cn-north-4.myhuaweicloud.com".into(),
            namespace: Some("ddn-k8s/docker.io".into()),
        },
        SourcePreset {
            id: "custom".into(),
            label: "自定义仓库".into(),
            registry: String::new(),
            namespace: None,
        },
    ]
}

pub fn namespace_for(source: &str) -> Option<String> {
    source_presets()
        .into_iter()
        .find(|preset| preset.id == source)
        .and_then(|preset| preset.namespace)
}

pub fn registry_for(source: &str, custom: Option<&str>) -> AppResult<String> {
    let presets = source_presets();
    if let Some(preset) = presets.iter().find(|p| p.id == source) {
        if preset.id == "custom" {
            let value = custom.unwrap_or("").trim();
            if value.is_empty() {
                return Err(AppError::Message("请填写自定义仓库地址".into()));
            }
            return Ok(value.trim_start_matches("https://").trim_start_matches("http://").to_string());
        }
        return Ok(preset.registry.clone());
    }
    Err(AppError::Message(format!("未知的数据源: {source}")))
}

pub async fn search_images(client: &Client, keyword: &str, page: u32) -> AppResult<SearchResponse> {
    let body: serde_json::Value = client
        .get(format!("{API_BASE}/search"))
        .query(&[
            ("query", keyword.to_string()),
            ("page", page.to_string()),
            ("page_size", PAGE_SIZE.to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let data = &body["data"];
    let items = data
        .get("list")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let total = data.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
    let total_pages = ((total + PAGE_SIZE as u64 - 1) / PAGE_SIZE as u64).max(1) as u32;
    let page = page.clamp(1, total_pages);

    let results: Vec<SearchResult> = items
        .iter()
        .map(|item| {
            let namespace = item.get("namespace").and_then(|v| v.as_str()).unwrap_or("library");
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let repository = if namespace.is_empty() {
                name.to_string()
            } else {
                format!("{namespace}/{name}")
            };
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\n', " ")
                .chars()
                .take(50)
                .collect();
            let updated: String = item
                .get("last_modified")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(10)
                .collect();

            SearchResult {
                repository,
                stars: item.get("star_count").and_then(|v| v.as_u64()).unwrap_or(0),
                pulls: item.get("pull_count").and_then(|v| v.as_u64()).unwrap_or(0),
                updated,
                description,
            }
        })
        .collect();

    Ok(SearchResponse {
        items: results,
        page,
        total_pages,
        total,
    })
}

pub async fn get_tags(client: &Client, repository: &str) -> AppResult<Vec<String>> {
    let body: serde_json::Value = client
        .get(format!("{API_BASE}/get_tags"))
        .query(&[
            ("repositories", repository),
            ("page", "1"),
            ("page_size", "100"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let items = body
        .get("data")
        .and_then(|v| v.get("list"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut tags: Vec<String> = items
        .iter()
        .filter_map(|item| item.get("tag_name").and_then(|v| v.as_str()).map(str::to_string))
        .collect();
    if tags.is_empty() {
        tags.push("latest".into());
    }
    Ok(tags)
}
