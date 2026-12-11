use docker_pull_tar_lib::commands::pull_image;
use docker_pull_tar_lib::models::DownloadRequest;
use docker_pull_tar_lib::progress::DownloadContext;
use std::fs;
use std::path::PathBuf;

#[tokio::test]
#[ignore = "需要外网访问 Docker Hub"]
async fn pulls_alpine_and_creates_tar() {
    let output = std::env::temp_dir().join("dpt-e2e-alpine");
    let _ = fs::remove_dir_all(&output);

    let request = DownloadRequest {
        image: "alpine".into(),
        tag: "3.20".into(),
        arch: "amd64".into(),
        source: "1ms".into(),
        registry: None,
        username: None,
        password: None,
        proxy_mode: "none".into(),
        proxy_host: None,
        proxy_user: None,
        proxy_pass: None,
        verify_ssl: false,
        output_dir: output.to_string_lossy().to_string(),
    };

    let context = DownloadContext::headless("e2e-test".into());
    let tar_path = pull_image(&context, &request).await.unwrap();
    assert!(PathBuf::from(&tar_path).exists(), "未生成 tar: {tar_path}");
    println!("GENERATED_TAR={tar_path}");
}
