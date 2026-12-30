//! Lays out what the engine needs to run: Python, its libraries and the helper programs.
use mossdl_mobile_core::Launch;
use std::path::Path;

pub fn prepare(data: &Path, libs: &Path) -> Result<Launch, String> {
    // MainActivity unpacks Python's files and writes `.ready` when they are complete.
    let home = data.join("files/python");
    // Android only runs programs from the library folder, under library names. Link
    // them to the names the engine looks for. The folder moves with every install.
    let bin = data.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    for (name, library) in [
        ("python3", "libpyexec.so"),
        ("ffmpeg", "libffmpeg.so"),
        ("qjs", "libqjs.so"),
        ("transfer-core", "libtransfer_core.so"),
    ] {
        let link = bin.join(name);
        if let Err(e) = std::fs::remove_file(&link) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
        std::os::unix::fs::symlink(libs.join(library), &link).map_err(|e| e.to_string())?;
    }
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    Ok(Launch {
        python: bin.join("python3"),
        app_dir: home.join("app"),
        data_dir: data.join("engine"),
        ready: Some(home.join(".ready")),
        env: vec![
            ("PYTHONHOME".into(), text(&home)),
            ("LD_LIBRARY_PATH".into(), text(libs)),
            ("PATH".into(), format!("{}:{path}", text(&bin))),
            ("TRANSFER_CORE_PATH".into(), text(&bin.join("transfer-core"))),
            ("HOME".into(), text(data)),
            ("TMPDIR".into(), text(&data.join("cache"))),
        ],
    })
}
