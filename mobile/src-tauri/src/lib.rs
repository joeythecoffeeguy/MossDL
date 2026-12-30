//! The Android shell around `mossdl-mobile-core`.
mod runtime;

use mossdl_mobile_core::Engine;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Manager, State};

type Shared<'a> = State<'a, Arc<Engine>>;

/// Where the installer unpacked the native libraries, transfer-core among them.
fn native_library_dir() -> Result<PathBuf, String> {
    let maps = std::fs::read_to_string("/proc/self/maps").map_err(|e| e.to_string())?;
    maps.lines()
        .filter(|line| line.ends_with("/libmossdl_mobile_lib.so"))
        .find_map(|line| line.find('/').map(|at| PathBuf::from(&line[at..])))
        .and_then(|library| library.parent().map(PathBuf::from))
        .ok_or_else(|| "cannot find the app's native libraries".into())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn add(engine: Shared<'_>, url: String, audio_only: bool, max_height: String) -> Result<(), String> {
    let engine = engine.inner().clone();
    blocking(move || engine.add(&url, audio_only, &max_height)).await
}

#[tauri::command]
async fn list(engine: Shared<'_>) -> Result<Vec<Value>, String> {
    let engine = engine.inner().clone();
    blocking(move || engine.list()).await
}

#[tauri::command]
async fn pause(engine: Shared<'_>, id: String) -> Result<(), String> {
    let engine = engine.inner().clone();
    blocking(move || engine.pause(&id)).await
}

#[tauri::command]
async fn resume(engine: Shared<'_>, id: String) -> Result<(), String> {
    let engine = engine.inner().clone();
    blocking(move || engine.resume(&id)).await
}

#[tauri::command]
async fn remove(engine: Shared<'_>, id: String, delete_files: bool) -> Result<(), String> {
    let engine = engine.inner().clone();
    blocking(move || engine.remove(&id, delete_files)).await
}

#[tauri::command]
async fn update_engine(engine: Shared<'_>, start: bool) -> Result<Value, String> {
    let engine = engine.inner().clone();
    blocking(move || engine.update(start)).await
}

/// A link another app shared to MossDL; MainActivity leaves it in this file.
#[tauri::command]
fn take_shared(app: tauri::AppHandle) -> Option<String> {
    let file = app.path().app_data_dir().ok()?.join("shared.txt");
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    Some(text)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            // MainActivity writes the phone's public Download folder here before Rust starts.
            let downloads = std::fs::read_to_string(data.join("download_dir.txt"))
                .map(PathBuf::from)
                .unwrap_or_else(|_| data.join("downloads"));
            let launch = runtime::prepare(&data, &native_library_dir()?)?;
            let engine = Arc::new(Engine::new(launch, downloads));
            app.manage(engine.clone());
            // The foreground service reads this count to know when to stop.
            std::thread::spawn(move || loop {
                match engine.busy() {
                    Ok(busy) => {
                        // Replaced in one step, so the service never reads a half-written count.
                        let next = data.join("active.next");
                        let written = std::fs::write(&next, busy.to_string())
                            .and_then(|()| std::fs::rename(&next, data.join("active")));
                        if let Err(err) = written {
                            eprintln!("[mobile] cannot record activity: {err}");
                        }
                    }
                    Err(err) => eprintln!("[mobile] cannot read activity: {err}"),
                }
                std::thread::sleep(Duration::from_secs(1));
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![add, list, pause, resume, remove, update_engine, take_shared])
        .run(tauri::generate_context!())
        .expect("MossDL could not start");
}
