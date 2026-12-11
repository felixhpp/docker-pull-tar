use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("网络请求失败: {0}")]
    Network(#[from] reqwest::Error),
    #[error("文件操作失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("数据解析失败: {0}")]
    Json(#[from] serde_json::Error),
    #[error("URL 解析失败: {0}")]
    Url(#[from] url::ParseError),
    #[error("无效的 HTTP 头: {0}")]
    InvalidHeader(#[from] reqwest::header::InvalidHeaderValue),
    #[error("SHA256 校验失败: 期望 {expected}, 实际 {actual}")]
    Checksum { expected: String, actual: String },
    #[error("{0}")]
    Message(String),
    #[error("任务已取消")]
    Cancelled,
}

impl From<AppError> for String {
    fn from(value: AppError) -> Self {
        value.to_string()
    }
}

impl serde::Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
