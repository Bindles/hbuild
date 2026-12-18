//! Generation receiver: inbox -> verify -> Reloader swap. SPEC 6.4.

use crate::inbox::{app_state_dir, inbox_dir};
use crate::manifest::{host_target, GenManifest};
use crate::status::{now_iso, write_status, Status};
use crate::verify::verify;
use hotreload::{Reloader, Request, Response};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Swapped { generation: u64, sha256: String },
    RolledBack { generation: u64, sha256: String },
    Rejected { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    generation: u64,
    manifest: GenManifest,
}

pub struct Receiver {
    app: String,
    reloader: Option<Arc<Reloader>>,
    generation: u64,
    current: Option<GenManifest>,
    previous: Option<GenManifest>,
    last_swap_ms: Option<u64>,
    last_error: Option<String>,
}

impl Receiver {
    /// Set up dirs, load `current.json` if present (`Reloader::open`), then one `poll()`.
    pub fn open(app: &str) -> Receiver {
        let state = app_state_dir(app);
        let _ = std::fs::create_dir_all(inbox_dir(app));
        let mut receiver = Receiver {
            app: app.to_string(),
            reloader: None,
            generation: 0,
            current: None,
            previous: None,
            last_swap_ms: None,
            last_error: None,
        };
        if let Some(record) = read_record(&state.join("current.json")) {
            let artifact = inbox_dir(app).join(&record.manifest.artifact);
            match Reloader::open(&artifact) {
                Ok(reloader) => {
                    receiver.reloader = Some(Arc::new(reloader));
                    receiver.generation = record.generation;
                    receiver.current = Some(record.manifest);
                }
                Err(error) => {
                    receiver.last_error = Some(format!("load current: {error}"));
                }
            }
        }
        if let Some(record) = read_record(&state.join("previous.json")) {
            receiver.previous = Some(record.manifest);
        }
        let _ = receiver.poll();
        receiver.write_status_now();
        receiver
    }

    pub fn app(&self) -> &str {
        &self.app
    }

    /// Swaps since this receiver started (persisted in `current.json`).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn current(&self) -> Option<&GenManifest> {
        self.current.as_ref()
    }

    pub fn previous(&self) -> Option<&GenManifest> {
        self.previous.as_ref()
    }

    pub fn reloader(&self) -> Option<Arc<Reloader>> {
        self.reloader.clone()
    }

    /// 1) handle `rollback.req`; 2) handle `inbox/manifest.json`; 3) None.
    pub fn poll(&mut self) -> Option<Event> {
        if self.consume_rollback_request() {
            match self.rollback() {
                Ok(()) => {
                    if let Some(current) = &self.current {
                        return Some(Event::RolledBack {
                            generation: self.generation,
                            sha256: current.sha256.clone(),
                        });
                    }
                }
                Err(error) => {
                    self.last_error = Some(error);
                    self.write_status_now();
                }
            }
        }

        let inbox = inbox_dir(&self.app);
        let manifest_path = inbox.join("manifest.json");
        if !manifest_path.is_file() {
            return None;
        }
        let text = match std::fs::read_to_string(&manifest_path) {
            Ok(text) => text,
            Err(error) => {
                let reason = format!("read manifest: {error}");
                let _ = std::fs::remove_file(&manifest_path);
                return Some(self.reject(reason));
            }
        };
        let manifest: GenManifest = match serde_json::from_str(&text) {
            Ok(manifest) => manifest,
            Err(error) => {
                let _ = std::fs::remove_file(&manifest_path);
                return Some(self.reject(format!("bad manifest json: {error}")));
            }
        };
        let artifact = inbox.join(&manifest.artifact);
        if let Err(reason) = verify(&manifest, &artifact, &self.app) {
            let _ = std::fs::remove_file(&manifest_path);
            return Some(self.reject(reason));
        }

        let already_current = self
            .current
            .as_ref()
            .map(|current| current.sha256 == manifest.sha256)
            .unwrap_or(false);
        if already_current {
            let _ = std::fs::remove_file(&manifest_path);
            return None;
        }

        let started = Instant::now();
        let loaded = if let Some(reloader) = self.reloader.clone() {
            reloader
                .reload_from(&artifact)
                .map(|_| ())
                .map_err(|error| error.to_string())
        } else {
            match Reloader::open(&artifact) {
                Ok(reloader) => {
                    self.reloader = Some(Arc::new(reloader));
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            }
        };
        let swap_ms = started.elapsed().as_millis() as u64;
        let _ = std::fs::remove_file(&manifest_path);

        match loaded {
            Ok(()) => {
                if let Some(old) = self.current.take() {
                    self.previous = Some(old);
                }
                self.current = Some(manifest);
                self.generation += 1;
                self.last_swap_ms = Some(swap_ms);
                self.last_error = None;
                self.write_records();
                self.write_status_now();
                self.prune_artifacts();
                Some(Event::Swapped {
                    generation: self.generation,
                    sha256: self
                        .current
                        .as_ref()
                        .map(|current| current.sha256.clone())
                        .unwrap_or_default(),
                })
            }
            Err(error) => Some(self.reject(format!("load failed: {error}"))),
        }
    }

    /// Load the previous generation as current (swap current/previous). No previous = Err.
    pub fn rollback(&mut self) -> Result<(), String> {
        let Some(previous) = self.previous.clone() else {
            return Err("no previous generation".to_string());
        };
        let artifact = inbox_dir(&self.app).join(&previous.artifact);
        verify(&previous, &artifact, &self.app)?;
        let started = Instant::now();
        if let Some(reloader) = self.reloader.clone() {
            reloader
                .reload_from(&artifact)
                .map_err(|error| format!("rollback load failed: {error}"))?;
        } else {
            let reloader = Reloader::open(&artifact)
                .map_err(|error| format!("rollback load failed: {error}"))?;
            self.reloader = Some(Arc::new(reloader));
        }
        let swap_ms = started.elapsed().as_millis() as u64;
        let old_current = self.current.replace(previous);
        self.previous = old_current;
        self.generation += 1;
        self.last_swap_ms = Some(swap_ms);
        self.last_error = None;
        self.write_records();
        self.write_status_now();
        Ok(())
    }

    /// Call the current generation. Err when no generation is loaded.
    pub fn handle(&self, req: Request) -> Result<Response, String> {
        let reloader = self
            .reloader
            .as_ref()
            .ok_or_else(|| "no generation loaded".to_string())?;
        reloader.handle(req).map_err(|error| error.to_string())
    }

    fn reject(&mut self, reason: String) -> Event {
        self.last_error = Some(reason.clone());
        self.write_status_now();
        Event::Rejected { reason }
    }

    fn consume_rollback_request(&self) -> bool {
        let path = inbox_dir(&self.app).join("rollback.req");
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
            true
        } else {
            false
        }
    }

    fn write_status_now(&self) {
        let state = if self.current.is_some() {
            "serving"
        } else if self.last_error.is_some() {
            "error"
        } else {
            "no_generation"
        };
        let status = Status {
            schema: 1,
            app: self.app.clone(),
            state: state.to_string(),
            generation: self.generation,
            current: self.current.as_ref().map(|m| m.sha256.clone()),
            previous: self.previous.as_ref().map(|m| m.sha256.clone()),
            target: host_target(),
            error: self.last_error.clone(),
            last_swap_ms: self.last_swap_ms,
            pid: std::process::id(),
            updated_at: now_iso(),
        };
        let _ = write_status(&self.app, &status);
    }

    fn write_records(&self) {
        let state = app_state_dir(&self.app);
        if let Some(current) = &self.current {
            let _ = write_json_atomic(
                &state.join("current.json"),
                &Record {
                    generation: self.generation,
                    manifest: current.clone(),
                },
            );
        }
        if let Some(previous) = &self.previous {
            let _ = write_json_atomic(
                &state.join("previous.json"),
                &Record {
                    generation: self.generation.saturating_sub(1),
                    manifest: previous.clone(),
                },
            );
        }
    }

    fn prune_artifacts(&self) {
        let inbox = inbox_dir(&self.app);
        let mut keep: Vec<&str> = Vec::new();
        if let Some(current) = &self.current {
            keep.push(current.artifact.as_str());
        }
        if let Some(previous) = &self.previous {
            keep.push(previous.artifact.as_str());
        }
        let Ok(entries) = std::fs::read_dir(&inbox) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "manifest.json" || name == "manifest.json.tmp" || name == "rollback.req" {
                continue;
            }
            if keep.iter().any(|kept| *kept == name) {
                continue;
            }
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Background thread: poll immediately, then every `interval`; call `on_event` for each event.
pub fn spawn_poller(
    receiver: Arc<Mutex<Receiver>>,
    interval: Duration,
    on_event: impl Fn(Event) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || loop {
        let event = match receiver.lock() {
            Ok(mut guard) => guard.poll(),
            Err(poisoned) => poisoned.into_inner().poll(),
        };
        if let Some(event) = event {
            on_event(event);
        }
        std::thread::sleep(interval);
    })
}

fn read_record(path: &Path) -> Option<Record> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

#[allow(dead_code)]
fn _path_hint(_: PathBuf) {}
