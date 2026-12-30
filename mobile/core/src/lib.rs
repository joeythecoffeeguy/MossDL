//! MossDL on a phone: the desktop app's Python engine and transfer-core, driven
//! by the same JSON-RPC calls.
mod engine;

pub use engine::Launch;
use engine::Process;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Engine {
    process: Process,
    download_dir: PathBuf,
    configured: AtomicBool,
}

/// States in which the engine has nothing left to do by itself.
const RESTING: [&str; 5] = ["paused", "completed", "failed", "needs_user", "canceled"];

impl Engine {
    pub fn new(launch: Launch, download_dir: PathBuf) -> Self {
        Self { process: Process::new(launch), download_dir, configured: AtomicBool::new(false) }
    }

    fn configure(&self) -> Result<(), String> {
        if self.configured.load(Ordering::Acquire) {
            return Ok(());
        }
        // There is no archive extractor on the phone, so leave archives as they are.
        let settings = json!({ "settings": { "general": { "autoExtractArchives": false } } });
        self.process.call("ui_settings_update", settings)?;
        self.configured.store(true, Ordering::Release);
        Ok(())
    }

    /// Add a link. `audio_only` and `max_height` apply to video and music sites.
    pub fn add(&self, url: &str, audio_only: bool, max_height: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.download_dir).map_err(|e| format!("Cannot use the download folder: {e}"))?;
        self.configure()?;
        let media = json!({
            "mediaMode": if audio_only { "audio_only" } else { "video_audio" },
            "mediaMaxResolution": max_height,
        });
        let params = json!({ "url": url.trim(), "destination": self.download_dir, "media_options": media });
        self.process.call("add_task", params).map(drop)
    }

    pub fn resume(&self, id: &str) -> Result<(), String> {
        self.process.call("resume_task", json!({ "id": id })).map(drop)
    }

    pub fn pause(&self, id: &str) -> Result<(), String> {
        self.process.call("pause_task", json!({ "id": id })).map(drop)
    }

    pub fn remove(&self, id: &str, delete_files: bool) -> Result<(), String> {
        let reply = self.process.call("delete_task", json!({ "ids": [id], "delete_files": delete_files }))?;
        match reply["skipped"][0]["reason"].as_str() {
            Some(reason) => Err(reason.to_owned()),
            None => Ok(()),
        }
    }

    /// Every download, oldest first.
    pub fn list(&self) -> Result<Vec<Value>, String> {
        let mut tasks = self.process.call("list_tasks", json!({}))?.as_array().cloned().unwrap_or_default();
        for task in &mut tasks {
            if let Some(error) = task["error"].as_str() {
                task["error"] = json!(explain(error));
            }
        }
        Ok(tasks)
    }

    /// How many downloads are still in progress or waiting their turn.
    pub fn busy(&self) -> Result<usize, String> {
        let tasks = self.list()?;
        Ok(tasks.iter().filter(|t| !RESTING.contains(&t["state"].as_str().unwrap_or(""))).count())
    }

    /// Start, or report on, the engine's own yt-dlp updater.
    pub fn update(&self, start: bool) -> Result<Value, String> {
        let action = if start { "update" } else { "status" };
        let status = self.process.call("media_components", json!({ "action": action }))?;
        // A downloaded update applies when the engine starts again. Wait until it is idle.
        if status["restart"] == true && status["running"] == false && self.busy()? == 0 {
            self.process.stop();
            self.configured.store(false, Ordering::Release);
        }
        Ok(status)
    }
}

/// Plainer words for errors a phone user is likely to meet.
fn explain(error: &str) -> String {
    if error.contains("(os error 17)") {
        // Shared storage hides files another install left behind, so the name looks free.
        "A leftover file has this name. Delete it from Download/MossDL, then tap Resume.".into()
    } else if error.starts_with("THROTTLED:") {
        "The site refused the download. Wait a little, then tap Resume.".into()
    } else if error.contains("not a bot") {
        "YouTube is asking to sign in from this network. Try another network, or later.".into()
    } else {
        error.to_owned()
    }
}
