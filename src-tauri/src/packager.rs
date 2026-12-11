use crate::error::{AppError, AppResult};
use flate2::read::GzDecoder;
use serde_json::json;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone)]
pub struct LayerMeta {
    pub fake_layer_id: String,
    pub parent_layer_id: Option<String>,
}

fn gunzip(source: &Path, target: &Path) -> io::Result<()> {
    let input = File::open(source)?;
    let mut decoder = GzDecoder::new(input);
    let mut output = File::create(target)?;
    io::copy(&mut decoder, &mut output)?;
    Ok(())
}

fn append_tree(builder: &mut tar::Builder<File>, dir: &Path, base: &Path) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let relative = path.strip_prefix(base).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, e.to_string())
        })?;
        if path.is_dir() {
            builder.append_dir(relative, &path)?;
            append_tree(builder, &path, base)?;
        } else {
            let mut file = File::open(&path)?;
            builder.append_file(relative, &mut file)?;
        }
    }
    Ok(())
}

pub fn create_image_tar(
    imgdir: &Path,
    repository: &str,
    tag: &str,
    arch: &str,
    output_dir: &Path,
    layers: &[LayerMeta],
    config_digest: &str,
    cancel: Option<&AtomicBool>,
) -> AppResult<PathBuf> {
    fs::create_dir_all(output_dir)?;

    let config_name = config_digest.strip_prefix("sha256:").unwrap_or(config_digest);
    let mut layer_paths = Vec::with_capacity(layers.len());

    for layer in layers {
        if let Some(flag) = cancel {
            if flag.load(Ordering::SeqCst) {
                return Err(AppError::Cancelled);
            }
        }
        let layer_dir = imgdir.join(&layer.fake_layer_id);
        let gz_path = layer_dir.join("layer_gzip.tar");
        let tar_path = layer_dir.join("layer.tar");

        if gz_path.exists() {
            gunzip(&gz_path, &tar_path)?;
            fs::remove_file(&gz_path)?;
        }
        if !tar_path.exists() {
            return Err(AppError::Message(format!(
                "缺少层文件: {}",
                tar_path.display()
            )));
        }

        let layer_json = json!({
            "id": layer.fake_layer_id,
            "parent": layer.parent_layer_id,
        });
        let mut json_file = File::create(layer_dir.join("json"))?;
        serde_json::to_writer(&mut json_file, &layer_json)?;

        layer_paths.push(format!("{}/layer.tar", layer.fake_layer_id));
    }

    let manifest = json!([{
        "Config": format!("{config_name}.json"),
        "RepoTags": [format!("{repository}:{tag}")],
        "Layers": layer_paths,
    }]);
    let mut manifest_file = File::create(imgdir.join("manifest.json"))?;
    serde_json::to_writer(&mut manifest_file, &manifest)?;

    let last_id = layers
        .last()
        .map(|l| l.fake_layer_id.clone())
        .unwrap_or_default();
    let repositories = json!({ repository: { tag: last_id } });
    let mut repositories_file = File::create(imgdir.join("repositories"))?;
    serde_json::to_writer(&mut repositories_file, &repositories)?;

    let safe_repo = repository.replace('/', "_");
    let final_path = output_dir.join(format!("{safe_repo}_{tag}_{arch}.tar"));
    let tar_file = File::create(&final_path)?;
    let mut builder = tar::Builder::new(tar_file);
    append_tree(&mut builder, imgdir, imgdir)?;
    builder.finish()?;

    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    #[test]
    fn creates_docker_load_structure() {
        let root = std::env::temp_dir().join(format!("dpt-test-{}", std::process::id()));
        let imgdir = root.join("layers");
        let layer_id = "abcdef123456";
        let layer_dir = imgdir.join(layer_id);
        fs::create_dir_all(&layer_dir).unwrap();

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"fake layer content").unwrap();
        let compressed = encoder.finish().unwrap();
        fs::write(layer_dir.join("layer_gzip.tar"), compressed).unwrap();
        fs::write(imgdir.join("cafebabe.json"), b"{}").unwrap();

        let layers = vec![LayerMeta {
            fake_layer_id: layer_id.into(),
            parent_layer_id: None,
        }];
        let output = root.join("output");
        let tar_path = create_image_tar(
            &imgdir,
            "library/nginx",
            "latest",
            "amd64",
            &output,
            &layers,
            "sha256:cafebabe",
            None,
        )
        .unwrap();

        let mut archive = tar::Archive::new(File::open(tar_path).unwrap());
        let names: Vec<String> = archive
            .entries()
            .unwrap()
            .map(|entry| {
                entry
                    .unwrap()
                    .path()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();

        assert!(
            names.iter().any(|name| name.ends_with("manifest.json")),
            "缺少 manifest.json: {names:?}"
        );
        assert!(
            names.iter().any(|name| name.ends_with("repositories")),
            "缺少 repositories: {names:?}"
        );
        assert!(
            names.iter().any(|name| name.ends_with("abcdef123456/layer.tar")),
            "缺少 layer.tar: {names:?}"
        );
        assert!(
            names.iter().any(|name| name.ends_with("cafebabe.json")),
            "缺少 config json: {names:?}"
        );

        let _ = fs::remove_dir_all(root);
    }
}
