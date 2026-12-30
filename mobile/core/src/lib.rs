//! MossDL on a phone: the same control plane and transfer-core as the desktop app,
//! without the Python engine. Anything the control plane would hand to Python is
//! refused here with a plain explanation.
use mossdl_control_plane::control_plane::router::{RouteDecision, RustControlPlane};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Engine {
    plane: RustControlPlane,
    download_dir: PathBuf,
    /// Downloads waiting for a free slot. On desktop the Python scheduler does this.
    waiting: Mutex<BTreeSet<String>>,
}

impl Engine {
    pub fn new(data_dir: PathBuf, download_dir: PathBuf, transfer_core: PathBuf) -> Self {
        let plane = RustControlPlane::new(data_dir, Arc::new(|_, _| {}), Arc::new(|_| {}));
        plane.set_transfer_core(transfer_core);
        Self { plane, download_dir, waiting: Mutex::default() }
    }

    fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        match self.plane.try_handle_native(method, &params, false)? {
            RouteDecision::Handled(value) => Ok(value),
            RouteDecision::ForwardToPython { reason } => Err(explain(reason)),
        }
    }

    /// Add a link and start it.
    pub fn add(&self, url: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.download_dir).map_err(|e| format!("Cannot use the download folder: {e}"))?;
        let task = self.call("add_task", json!({ "url": url.trim(), "destination": self.download_dir }))?;
        let id = task["id"].as_str().ok_or("The download was not created.")?;
        self.start("download_task", id)
    }

    pub fn resume(&self, id: &str) -> Result<(), String> {
        self.start("resume_task", id)
    }

    fn start(&self, method: &str, id: &str) -> Result<(), String> {
        let mut waiting = self.waiting.lock().unwrap_or_else(|p| p.into_inner());
        match self.plane.try_handle_native(method, &json!({ "id": id }), false)? {
            RouteDecision::ForwardToPython { reason: "direct_scheduler_policy" } => {
                waiting.insert(id.to_owned());
                Ok(())
            }
            RouteDecision::ForwardToPython { reason } => Err(explain(reason)),
            RouteDecision::Handled(_) => {
                waiting.remove(id);
                Ok(())
            }
        }
    }

    pub fn pause(&self, id: &str) -> Result<(), String> {
        if self.waiting.lock().unwrap_or_else(|p| p.into_inner()).remove(id) {
            return Ok(());
        }
        self.call("pause_task", json!({ "id": id })).map(drop)
    }

    pub fn remove(&self, id: &str, delete_files: bool) -> Result<(), String> {
        self.waiting.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
        let reply = self.call("delete_task", json!({ "ids": [id], "delete_files": delete_files }))?;
        match reply["skipped"][0]["reason"].as_str() {
            Some(reason) => Err(reason.to_owned()),
            None => Ok(()),
        }
    }

    /// Every download, newest state, with `waiting` set on queued ones.
    pub fn list(&self) -> Result<Vec<Value>, String> {
        let mut tasks = self.call("list_tasks", json!({}))?.as_array().cloned().unwrap_or_default();
        let waiting = self.waiting.lock().unwrap_or_else(|p| p.into_inner());
        for task in &mut tasks {
            task["waiting"] = json!(task["id"].as_str().is_some_and(|id| waiting.contains(id)));
            // Shared storage hides files another install left behind, so the name looks free.
            if task["error"].as_str().is_some_and(|e| e.contains("(os error 17)")) {
                task["error"] = json!("A leftover file has this name. Delete it from Download/MossDL, then tap Resume.");
            }
        }
        Ok(tasks)
    }

    /// Start waiting downloads when a slot is free, and say how many are running or waiting.
    pub fn tick(&self) -> usize {
        let queued: Vec<String> = self.waiting.lock().unwrap_or_else(|p| p.into_inner()).iter().cloned().collect();
        for id in queued {
            if let Err(err) = self.start("resume_task", &id) {
                eprintln!("[mobile] waiting download {id} was dropped: {err}");
                self.waiting.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
            }
        }
        let running = self.list().map_or(0, |tasks| tasks.iter().filter(|t| t["state"] == "downloading").count());
        running + self.waiting.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
}

fn explain(reason: &str) -> String {
    match reason {
        "provider_or_non_file" => "This version only downloads direct file links. Pages, video sites and file hosts are not supported yet.",
        "direct_unsupported_content" => "The link leads to a web page or stream, not a file. That is not supported yet.",
        "direct_probe_failed" => "The server did not offer this file. Check the link.",
        "direct_probe_timeout" => "The server took too long to answer. Try again.",
        "direct_core_unavailable" => "The download engine could not start on this phone.",
        "duplicate_task" => "This link is already in the list.",
        "duplicate_destination" => "A file with this name is already in the MossDL folder.",
        other => return format!("Not supported on the phone yet ({other})."),
    }
    .to_owned()
}
