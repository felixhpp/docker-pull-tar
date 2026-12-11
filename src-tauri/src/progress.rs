use crate::models::{LayerProgress, LayerStatus, ProgressPayload};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const EMIT_INTERVAL: Duration = Duration::from_millis(180);
const SPEED_WINDOW: Duration = Duration::from_secs(5);

pub struct DownloadContext {
    app: Option<AppHandle>,
    pub task_id: String,
    pub cancel: Arc<AtomicBool>,
    layers: Mutex<Vec<LayerProgress>>,
    last_emit: Mutex<Instant>,
    samples: Mutex<Vec<(Instant, u64)>>,
    total_bytes: AtomicU64,
    phase_info: Mutex<(String, String)>,
}

impl DownloadContext {
    pub fn new(app: AppHandle, task_id: String, cancel: Arc<AtomicBool>) -> Self {
        Self {
            app: Some(app),
            task_id,
            cancel,
            layers: Mutex::new(Vec::new()),
            last_emit: Mutex::new(Instant::now() - EMIT_INTERVAL),
            samples: Mutex::new(Vec::new()),
            total_bytes: AtomicU64::new(0),
            phase_info: Mutex::new((String::new(), String::new())),
        }
    }

    pub fn headless(task_id: String) -> Self {
        Self {
            app: None,
            task_id,
            cancel: Arc::new(AtomicBool::new(false)),
            layers: Mutex::new(Vec::new()),
            last_emit: Mutex::new(Instant::now() - EMIT_INTERVAL),
            samples: Mutex::new(Vec::new()),
            total_bytes: AtomicU64::new(0),
            phase_info: Mutex::new((String::new(), String::new())),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn add_layer(&self, id: String, label: String, total: u64) {
        let mut layers = self.layers.lock().unwrap();
        if !layers.iter().any(|l| l.id == id) {
            layers.push(LayerProgress {
                id,
                label,
                total,
                downloaded: 0,
                status: LayerStatus::Pending,
                speed: 0.0,
            });
        }
    }

    pub fn set_status(&self, id: &str, status: LayerStatus) {
        if let Some(layer) = self
            .layers
            .lock()
            .unwrap()
            .iter_mut()
            .find(|l| l.id == id)
        {
            layer.status = status;
        }
        self.emit(false);
    }

    pub fn update(&self, id: &str, downloaded: u64, throttle: bool) {
        let delta = {
            let mut layers = self.layers.lock().unwrap();
            if let Some(layer) = layers.iter_mut().find(|l| l.id == id) {
                let delta = downloaded.saturating_sub(layer.downloaded);
                layer.downloaded = downloaded;
                if layer.status == LayerStatus::Pending {
                    layer.status = LayerStatus::Downloading;
                }
                Some(delta)
            } else {
                None
            }
        };
        if let Some(delta) = delta {
            self.total_bytes.fetch_add(delta, Ordering::Relaxed);
        }
        let mut samples = self.samples.lock().unwrap();
        let now = Instant::now();
        samples.push((now, self.total_bytes.load(Ordering::Relaxed)));
        samples.retain(|(t, _)| now.duration_since(*t) < SPEED_WINDOW);
        drop(samples);
        self.emit(throttle);
    }

    pub fn phase(&self, phase: &str, message: &str) {
        *self.phase_info.lock().unwrap() = (phase.to_string(), message.to_string());
        self.emit_with(phase, message, None, None, true);
    }

    pub fn error(&self, message: &str) {
        self.emit_with("error", "下载失败", None, Some(message.to_string()), true);
    }

    pub fn done(&self, final_path: &str) {
        self.emit_with(
            "done",
            "镜像打包完成",
            Some(final_path.to_string()),
            None,
            true,
        );
    }

    fn emit(&self, throttle: bool) {
        let (phase, message) = self.phase_info.lock().unwrap().clone();
        self.emit_with(&phase, &message, None, None, throttle);
    }

    fn emit_with(
        &self,
        phase: &str,
        message: &str,
        final_path: Option<String>,
        error: Option<String>,
        force: bool,
    ) {
        let now = Instant::now();
        let mut last = self.last_emit.lock().unwrap();
        if !force && now.duration_since(*last) < EMIT_INTERVAL {
            return;
        }
        *last = now;
        drop(last);

        let layers = self.layers.lock().unwrap().clone();
        let total: u64 = layers.iter().map(|l| l.total).sum();
        let downloaded: u64 = layers.iter().map(|l| l.downloaded).sum();
        let percent = if total > 0 {
            (downloaded as f64 / total as f64 * 100.0).min(100.0)
        } else {
            0.0
        };

        let speed = {
            let samples = self.samples.lock().unwrap();
            if samples.len() < 2 {
                0.0
            } else {
                let first = samples.first().unwrap();
                let last = samples.last().unwrap();
                let dt = last.0.duration_since(first.0).as_secs_f64();
                if dt > 0.0 {
                    (last.1.saturating_sub(first.1)) as f64 / dt
                } else {
                    0.0
                }
            }
        };

        let payload = ProgressPayload {
            task_id: self.task_id.clone(),
            phase: phase.to_string(),
            message: message.to_string(),
            layers,
            overall_percent: percent,
            speed,
            final_path,
            error,
        };

        if let Some(app) = &self.app {
            let _ = app.emit("download-progress", payload);
        }
    }
}
