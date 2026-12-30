//! The engine process: one JSON request or reply per line.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How to start Python with MossDL's engine.
#[derive(Clone)]
pub struct Launch {
    pub python: PathBuf,
    /// Holds the `engine` and `plugins` directories.
    pub app_dir: PathBuf,
    pub data_dir: PathBuf,
    pub env: Vec<(String, String)>,
    /// A file that appears once Python's own files are in place.
    pub ready: Option<PathBuf>,
}

type Pending = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

struct Running {
    child: Child,
    stdin: ChildStdin,
    pending: Pending,
}

pub struct Process {
    launch: Launch,
    running: Mutex<Option<Running>>,
    next_id: Mutex<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Process {
    pub fn new(launch: Launch) -> Self {
        Self { launch, running: Mutex::default(), next_id: Mutex::default() }
    }

    fn start(&self) -> Result<Running, String> {
        if let Some(marker) = &self.launch.ready {
            let started = Instant::now();
            while !marker.exists() {
                if started.elapsed() > Duration::from_secs(120) {
                    return Err("MossDL could not unpack its files. Free some space and reopen it.".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let mut child = Command::new(&self.launch.python)
            .arg("-u")
            .arg("-c")
            .arg(include_str!("../bootstrap.py"))
            .arg(&self.launch.data_dir)
            .env("PYTHONPATH", &self.launch.app_dir)
            .envs(self.launch.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&self.launch.app_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("The download engine could not start: {e}"))?;
        let stdin = child.stdin.take().ok_or("The engine has no input.")?;
        let stdout = child.stdout.take().ok_or("The engine has no output.")?;
        let stderr = child.stderr.take().ok_or("The engine has no error output.")?;
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                eprintln!("[engine] {line}");
            }
        });
        let pending = Pending::default();
        let replies = pending.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(reply) = serde_json::from_str::<Value>(&line) else {
                    eprintln!("[engine] {line}");
                    continue;
                };
                if let Some(waiter) = reply["id"].as_u64().and_then(|id| lock(&replies).remove(&id)) {
                    // The caller may have timed out and gone; that is not an error here.
                    let _ = waiter.send(reply);
                }
            }
            // The process ended: wake everyone still waiting.
            lock(&replies).clear();
        });
        Ok(Running { child, stdin, pending })
    }

    /// Send one request, starting or restarting the engine if it is not running.
    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = {
            let mut next = lock(&self.next_id);
            *next += 1;
            *next
        };
        let (sender, receiver) = channel();
        {
            let mut running = lock(&self.running);
            let alive = running.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None)));
            if !alive {
                *running = Some(self.start()?);
            }
            let engine = running.as_mut().ok_or("The download engine is not running.")?;
            lock(&engine.pending).insert(id, sender);
            let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
            writeln!(engine.stdin, "{request}").map_err(|e| format!("The download engine stopped: {e}"))?;
        }
        // The first call includes starting Python, which is slow on old phones.
        let reply = receiver
            .recv_timeout(Duration::from_secs(90))
            .map_err(|_| "The download engine did not answer.".to_owned())?;
        match reply.get("error") {
            Some(error) => Err(error["message"].as_str().unwrap_or("The engine failed.").to_owned()),
            None => Ok(reply["result"].clone()),
        }
    }

    /// Stop the engine; the next call starts a fresh one.
    pub fn stop(&self) {
        if let Some(mut running) = lock(&self.running).take() {
            // Closing its input asks the engine to save and exit.
            drop(running.stdin);
            for _ in 0..50 {
                if !matches!(running.child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if let Err(e) = running.child.kill().and_then(|()| running.child.wait().map(drop)) {
                eprintln!("[mobile] could not stop the engine: {e}");
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
    }
}
