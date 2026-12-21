//! Child-process supervisor for the bundled `karma-server` dedicated server binary.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use crate::config_gen::generate_server_toml;
use crate::model::HostServerConfig;

const MAX_LOG_LINES: usize = 800;

/// Manages a single local `karma-server` child process with non-blocking console streaming.
pub struct HostProcessManager {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    logs: Arc<Mutex<VecDeque<String>>>,
    started_at: Option<Instant>,
}

impl Default for HostProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HostProcessManager {
    pub fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(256))),
            started_at: None,
        }
    }

    pub fn is_running(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                self.push_log(format!("[launcher] Server exited with status: {status}"));
                self.child = None;
                self.stdin = None;
                self.started_at = None;
                false
            }
            Ok(None) => true,
            Err(_) => false,
        }
    }

    pub fn uptime_secs(&self) -> Option<u64> {
        self.started_at.map(|t| t.elapsed().as_secs())
    }

    pub fn push_log(&self, line: String) {
        if let Ok(mut guard) = self.logs.lock() {
            if guard.len() >= MAX_LOG_LINES {
                guard.pop_front();
            }
            guard.push_back(line);
        }
    }

    pub fn clear_logs(&self) {
        if let Ok(mut guard) = self.logs.lock() {
            guard.clear();
        }
    }

    pub fn snapshot_logs(&self) -> Vec<String> {
        self.logs
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Resolves the `karma-server` executable path relative to the launcher binary or working dir.
    pub fn resolve_server_exe(configured: &str) -> PathBuf {
        let raw = PathBuf::from(configured.trim());
        if raw.is_absolute() && raw.is_file() {
            return raw;
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let sibling = dir.join(&raw);
            if sibling.is_file() {
                return sibling;
            }
            let alt_name = if cfg!(windows) {
                "karma-server.exe"
            } else {
                "karma-server"
            };
            let sibling_alt = dir.join(alt_name);
            if sibling_alt.is_file() {
                return sibling_alt;
            }
        }
        raw
    }

    /// Writes `server.toml` and spawns `karma-server` with piped console streams.
    pub fn start(&mut self, cfg: &HostServerConfig) -> anyhow::Result<()> {
        if self.is_running() {
            bail!("Dedicated server is already running.");
        }
        let exe = Self::resolve_server_exe(&cfg.server_exe_path);
        if !exe.is_file() {
            bail!(
                "Dedicated server binary not found at {}. Build or place karma-server next to the launcher.",
                exe.display()
            );
        }
        let work_dir = exe
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));

        let toml_path = crate::config_gen::resolve_server_toml_path(cfg);
        if let Some(parent) = toml_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let toml_text = generate_server_toml(cfg);
        std::fs::write(&toml_path, toml_text)
            .with_context(|| format!("Failed to write {}", toml_path.display()))?;

        let mut cmd = Command::new(&exe);
        cmd.current_dir(&work_dir)
            .arg("--config")
            .arg(&toml_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("Failed to spawn {}", exe.display()))?;

        let stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            let logs = Arc::clone(&self.logs);
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut g) = logs.lock() {
                        if g.len() >= MAX_LOG_LINES {
                            g.pop_front();
                        }
                        g.push_back(line);
                    }
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = Arc::clone(&self.logs);
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut g) = logs.lock() {
                        if g.len() >= MAX_LOG_LINES {
                            g.pop_front();
                        }
                        g.push_back(format!("[stderr] {line}"));
                    }
                }
            });
        }

        self.push_log(format!(
            "[launcher] Started {} (--config {})",
            exe.display(),
            toml_path.display()
        ));
        self.child = Some(child);
        self.stdin = stdin;
        self.started_at = Some(Instant::now());
        Ok(())
    }

    /// Sends one interactive console command (`status`, `say ...`, `reload`, `kick ...`, `stop`).
    pub fn send_command(&mut self, command: &str) -> anyhow::Result<()> {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let Some(stdin) = self.stdin.as_mut() else {
            bail!("Server is not running.");
        };
        writeln!(stdin, "{trimmed}")?;
        stdin.flush()?;
        self.push_log(format!("> {trimmed}"));
        Ok(())
    }

    /// Gracefully stops the server via `stop`, falling back to `kill()` after 1.5 s.
    pub fn stop(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "stop");
            let _ = stdin.flush();
        }
        if let Some(mut child) = self.child.take() {
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    self.push_log("[launcher] Dedicated server stopped cleanly.".to_owned());
                    self.started_at = None;
                    return;
                }
                thread::sleep(Duration::from_millis(40));
            }
            let _ = child.kill();
            let _ = child.wait();
            self.push_log("[launcher] Dedicated server terminated.".to_owned());
        }
        self.started_at = None;
    }
}

impl Drop for HostProcessManager {
    fn drop(&mut self) {
        self.stop();
    }
}
