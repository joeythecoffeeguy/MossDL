//! Drives the phone bridge and the real Python engine against a local server.
//! Set MOSSDL_TRANSFER_CORE to a built transfer-core and MOSSDL_PYTHON to a
//! Python that has the packages in scripts/python-requirements.txt.
use mossdl_mobile_core::{Engine, Launch};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

const SIZE: usize = 24 * 1024 * 1024;

fn body() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8).collect()
}

/// A tiny server with byte ranges, slow enough to pause in the middle.
fn serve(mut stream: TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let (mut head, mut range) = (false, None);
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 2 {
        let lower = line.to_ascii_lowercase();
        head |= lower.starts_with("head ");
        if let Some(value) = lower.strip_prefix("range: bytes=") {
            let (a, b) = value.trim().split_once('-').unwrap();
            range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap_or(SIZE - 1).min(SIZE - 1)));
        }
        line.clear();
    }
    let (start, end) = range.unwrap_or((0, SIZE - 1));
    let status = if range.is_some() { "206 Partial Content" } else { "200 OK" };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{SIZE}\r\nAccept-Ranges: bytes\r\nContent-Type: application/zip\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
        end - start + 1
    );
    if stream.write_all(header.as_bytes()).is_err() || head {
        return;
    }
    for chunk in body()[start..=end].chunks(64 * 1024) {
        if stream.write_all(chunk).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn wait_for(engine: &Engine, what: &str, done: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let started = Instant::now();
    loop {
        let task = engine.list().unwrap().remove(0);
        if done(&task) {
            return task;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "timed out waiting for {what}: {task}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn downloads_pauses_resumes_and_deletes() {
    let core = std::env::var("MOSSDL_TRANSFER_CORE").expect("MOSSDL_TRANSFER_CORE");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack.zip", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    let root = std::env::temp_dir().join(format!("mossdl-mobile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let python = std::env::var("MOSSDL_PYTHON").expect("MOSSDL_PYTHON");
    let launch = Launch {
        python: python.into(),
        app_dir: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        data_dir: root.join("data"),
        env: vec![("TRANSFER_CORE_PATH".into(), core)],
        ready: None,
    };
    let engine = Engine::new(launch, root.join("Download"));

    engine.add(&url, false, "best").unwrap();
    let id = wait_for(&engine, "first bytes", |t| t["completed_bytes"].as_u64().unwrap_or(0) > 0)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    engine.pause(&id).unwrap();
    let paused = wait_for(&engine, "pause", |t| t["state"] == "paused");
    assert!((paused["completed_bytes"].as_u64().unwrap() as usize) < SIZE);

    // A person cannot tap Resume faster than this; the engine is still winding down before.
    std::thread::sleep(Duration::from_secs(2));
    engine.resume(&id).unwrap();
    wait_for(&engine, "completion", |t| t["state"] == "completed");
    let file = root.join("Download/pack.zip");
    assert_eq!(Sha256::digest(std::fs::read(&file).unwrap()), Sha256::digest(body()));
    assert_eq!(engine.busy().unwrap(), 0);

    engine.remove(&id, true).unwrap();
    assert!(engine.list().unwrap().is_empty());
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&root);
}
