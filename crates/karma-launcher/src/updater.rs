//! Non-blocking background GitHub Release update checker for the standalone KARMA Online Launcher.
//!
//! Fetches `https://api.github.com/repos/cxq9dev/KARMA/releases/latest` on a dedicated
//! worker thread using zero extra crates (Windows inbox `curl.exe` with `CREATE_NO_WINDOW`) so the
//! `egui` UI thread NEVER blocks and ZERO console windows flash.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::model::{LAUNCHER_VERSION, is_newer_semver, parse_github_latest_release_json};

pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/cxq9dev/KARMA/releases/latest";
pub const LATEST_RELEASE_PAGE_URL: &str =
    "https://github.com/cxq9dev/KARMA/releases/latest";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateCheckStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_tag: String,
    },
    UpdateAvailable {
        latest_tag: String,
        release_url: String,
    },
    Error(String),
}

/// Asynchronous background release checker.
pub struct UpdateCheckClient {
    tx: Sender<()>,
    rx: Receiver<UpdateCheckStatus>,
    in_flight: bool,
}

impl Default for UpdateCheckClient {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateCheckClient {
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<()>();
        let (res_tx, res_rx) = mpsc::channel::<UpdateCheckStatus>();

        thread::Builder::new()
            .name("karma-launcher-updater".to_owned())
            .spawn(move || {
                while req_rx.recv().is_ok() {
                    let status = fetch_latest_release_status();
                    let _ = res_tx.send(status);
                }
            })
            .ok();

        Self {
            tx: req_tx,
            rx: res_rx,
            in_flight: false,
        }
    }

    pub fn is_checking(&self) -> bool {
        self.in_flight
    }

    pub fn trigger_check(&mut self) {
        if self.in_flight {
            return;
        }
        if self.tx.send(()).is_ok() {
            self.in_flight = true;
        }
    }

    pub fn poll(&mut self) -> Option<UpdateCheckStatus> {
        let mut latest = None;
        while let Ok(st) = self.rx.try_recv() {
            self.in_flight = false;
            latest = Some(st);
        }
        latest
    }
}

fn fetch_latest_release_status() -> UpdateCheckStatus {
    let raw = match http_get_text(LATEST_RELEASE_API_URL) {
        Ok(body) => body,
        Err(err) => return UpdateCheckStatus::Error(err),
    };
    let Some((tag, url)) = parse_github_latest_release_json(&raw) else {
        return UpdateCheckStatus::Error(
            "Could not read latest release tag from GitHub response.".to_owned(),
        );
    };
    let release_url = if url.is_empty() {
        LATEST_RELEASE_PAGE_URL.to_owned()
    } else {
        url
    };
    if is_newer_semver(LAUNCHER_VERSION, &tag) {
        UpdateCheckStatus::UpdateAvailable {
            latest_tag: tag,
            release_url,
        }
    } else {
        UpdateCheckStatus::UpToDate { latest_tag: tag }
    }
}

fn http_get_text(url: &str) -> Result<String, String> {
    let mut cmd = std::process::Command::new("curl.exe");
    cmd.args([
        "-sSL",
        "--fail",
        "--max-time",
        "8",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: karma-online-launcher",
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Update check unavailable ({e})."))?;
    if !out.status.success() {
        return Err(format!(
            "GitHub release check failed (HTTP/curl status {}).",
            out.status
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}
