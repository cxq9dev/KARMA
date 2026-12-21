//! Non-blocking background master-list & relay ping client.
//!
//! Queries configured regional `MYRL` v1 master relays (US-West, EU-Central, SA-East, plus any custom
//! relays in Settings) on a worker thread via `karma_mp_proto::{query_master_list, ping_relay_ms}`
//! so the `egui` UI thread NEVER blocks on UDP I/O.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use karma_mp_proto::{
    MasterServerEntry, REGION_AP_EAST, REGION_AUTO, REGION_CUSTOM, REGION_EU_CENTRAL,
    REGION_LOCAL_LAN, REGION_SA, REGION_US_EAST, RoomCode, ping_relay_ms, query_master_list,
};

use crate::model::{
    OFFICIAL_EU_CENTRAL_RELAY, OFFICIAL_SA_EAST_RELAY, OFFICIAL_US_WEST_RELAY, RelayStatus,
    ServerEntry,
};

#[derive(Clone, Debug)]
pub struct MasterRefreshResult {
    pub servers: Vec<ServerEntry>,
    pub relays: Vec<RelayStatus>,
}

/// Background worker handle for asynchronous master-list & ping queries.
pub struct MasterQueryClient {
    tx: Sender<Vec<(String, String)>>,
    rx: Receiver<MasterRefreshResult>,
    in_flight: bool,
}

impl Default for MasterQueryClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MasterQueryClient {
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<Vec<(String, String)>>();
        let (res_tx, res_rx) = mpsc::channel::<MasterRefreshResult>();

        thread::Builder::new()
            .name("karma-launcher-master".to_owned())
            .spawn(move || {
                while let Ok(targets) = req_rx.recv() {
                    let result = query_all_relays(&targets);
                    let _ = res_tx.send(result);
                }
            })
            .ok();

        Self {
            tx: req_tx,
            rx: res_rx,
            in_flight: false,
        }
    }

    pub fn is_refreshing(&self) -> bool {
        self.in_flight
    }

    /// Triggers an asynchronous refresh across the default official relays + user custom relays.
    pub fn trigger_refresh(&mut self, custom_relays: &[String]) {
        if self.in_flight {
            return;
        }
        let mut targets = vec![
            ("US-West".to_owned(), OFFICIAL_US_WEST_RELAY.to_owned()),
            ("EU-Central".to_owned(), OFFICIAL_EU_CENTRAL_RELAY.to_owned()),
            ("SA-East".to_owned(), OFFICIAL_SA_EAST_RELAY.to_owned()),
        ];
        for (idx, ep) in custom_relays.iter().enumerate() {
            let trimmed = ep.trim();
            if !trimmed.is_empty()
                && !targets
                    .iter()
                    .any(|(_, existing)| existing.eq_ignore_ascii_case(trimmed))
            {
                targets.push((format!("Custom {}", idx + 1), trimmed.to_owned()));
            }
        }
        if self.tx.send(targets).is_ok() {
            self.in_flight = true;
        }
    }

    /// Polls for a completed refresh result without blocking the UI thread.
    pub fn poll(&mut self) -> Option<MasterRefreshResult> {
        let mut latest = None;
        while let Ok(res) = self.rx.try_recv() {
            latest = Some(res);
            self.in_flight = false;
        }
        latest
    }
}

/// Formats a `MYRL` wire `region_id` combined with the queried relay's human label.
pub fn format_region_label(region_id: u8, relay_label: &str) -> String {
    if !relay_label.starts_with("Custom") && !relay_label.trim().is_empty() {
        return relay_label.to_owned();
    }
    match region_id {
        REGION_US_EAST => "US-East".to_owned(),
        REGION_EU_CENTRAL => "EU-Central".to_owned(),
        REGION_SA => "South America".to_owned(),
        REGION_AP_EAST => "Asia-Pacific".to_owned(),
        REGION_LOCAL_LAN => "LAN".to_owned(),
        REGION_AUTO | REGION_CUSTOM => {
            if relay_label.trim().is_empty() {
                "Custom".to_owned()
            } else {
                relay_label.to_owned()
            }
        }
        _ => relay_label.to_owned(),
    }
}

/// Normalizes a version string for display (`"4.2.4"` -> `"v4.2.4"`, empty -> current launcher version).
fn format_version_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return concat!("v", env!("CARGO_PKG_VERSION")).to_owned();
    }
    if trimmed.starts_with('v') || trimmed.starts_with('V') {
        format!("v{}", &trimmed[1..])
    } else {
        format!("v{trimmed}")
    }
}

/// Converts a wire `MasterServerEntry` returned by `karma_mp_proto::query_master_list`
/// into a desktop browser `ServerEntry` row.
pub fn server_entry_from_master(
    entry: MasterServerEntry,
    relay_label: &str,
    endpoint: &str,
    ping_ms: Option<u32>,
) -> ServerEntry {
    let is_dedicated = entry.is_dedicated();
    let has_lua = entry.has_lua();
    let password_required = entry.has_password();
    let is_public = entry.is_public();

    let room_code = if entry.room_code == RoomCode::ZERO {
        String::new()
    } else {
        entry.room_code.format_string()
    };
    let address = entry.server_addr.trim().to_owned();
    let region = format_region_label(entry.region_id, relay_label);

    let name = if !entry.name.trim().is_empty() {
        entry.name.trim().to_owned()
    } else if !entry.host_name.trim().is_empty() {
        format!("{}'s Lobby", entry.host_name.trim())
    } else if is_dedicated {
        "Dedicated Server".to_owned()
    } else {
        "Public Lobby".to_owned()
    };

    let description = if !entry.description.trim().is_empty() {
        entry.description.trim().to_owned()
    } else if is_dedicated {
        if entry.host_name.trim().is_empty() {
            format!("Dedicated server listed via {region} master relay.")
        } else {
            format!(
                "Dedicated server operated by {} via {region} master relay.",
                entry.host_name.trim()
            )
        }
    } else if !entry.host_name.trim().is_empty() {
        format!(
            "Peer-hosted lobby by {} on {region} relay.",
            entry.host_name.trim()
        )
    } else {
        format!("Peer-hosted lobby on {region} relay.")
    };

    let mut tags: Vec<String> = entry
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if tags.is_empty() {
        tags.push(if is_dedicated {
            "dedicated".to_owned()
        } else {
            "freeroam".to_owned()
        });
    }

    let id = if entry.server_id != 0 {
        format!("ded:{:016x}", entry.server_id)
    } else if !address.is_empty() {
        format!("addr:{}", address.to_ascii_lowercase())
    } else if !room_code.is_empty() {
        format!("room:{endpoint}:{room_code}")
    } else {
        format!("srv:{endpoint}:{name}")
    };

    ServerEntry {
        id,
        name,
        description,
        address,
        room_code,
        relay_addr: endpoint.to_owned(),
        region,
        players: entry.player_count,
        max_players: entry.max_players.max(1),
        ping_ms,
        version: format_version_tag(&entry.version),
        tags,
        is_public,
        password_required,
        is_dedicated,
        has_lua,
        source_relay: endpoint.to_owned(),
    }
}

/// Merges and deduplicates entries gathered across multiple regional relays, preferring the
/// lower-latency observation when a dedicated server is registered on more than one relay.
pub fn merge_and_sort_servers(batches: Vec<Vec<ServerEntry>>) -> Vec<ServerEntry> {
    let mut all_servers: Vec<ServerEntry> = Vec::new();
    for entries in batches {
        for entry in entries {
            if let Some(existing) = all_servers.iter_mut().find(|ex| {
                ex.id == entry.id
                    || (!entry.address.is_empty()
                        && ex.address.eq_ignore_ascii_case(&entry.address))
                    || (!entry.room_code.is_empty()
                        && ex.room_code.eq_ignore_ascii_case(&entry.room_code))
            }) {
                let better_ping = match (existing.ping_ms, entry.ping_ms) {
                    (Some(old), Some(new)) => new < old,
                    (None, Some(_)) => true,
                    _ => false,
                };
                if better_ping {
                    *existing = entry;
                }
            } else {
                all_servers.push(entry);
            }
        }
    }

    // Sort: Dedicated servers first, then players desc, then ping asc, then name asc.
    all_servers.sort_by(|a, b| {
        b.is_dedicated
            .cmp(&a.is_dedicated)
            .then_with(|| b.players.cmp(&a.players))
            .then_with(|| {
                a.ping_ms
                    .unwrap_or(u32::MAX)
                    .cmp(&b.ping_ms.unwrap_or(u32::MAX))
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    all_servers
}

fn query_all_relays(targets: &[(String, String)]) -> MasterRefreshResult {
    let mut handles = Vec::with_capacity(targets.len());
    for (label, endpoint) in targets {
        let label_c = label.clone();
        let ep_c = endpoint.clone();
        handles.push(thread::spawn(move || query_single_relay(&label_c, &ep_c)));
    }

    let mut batches: Vec<Vec<ServerEntry>> = Vec::with_capacity(targets.len());
    let mut all_relays: Vec<RelayStatus> = Vec::with_capacity(targets.len());

    for handle in handles {
        if let Ok((status, entries)) = handle.join() {
            all_relays.push(status);
            batches.push(entries);
        }
    }

    MasterRefreshResult {
        servers: merge_and_sort_servers(batches),
        relays: all_relays,
    }
}

fn query_single_relay(label: &str, endpoint: &str) -> (RelayStatus, Vec<ServerEntry>) {
    let ping_timeout = Duration::from_millis(800);
    let list_timeout = Duration::from_millis(1200);
    let ping_ms = ping_relay_ms(endpoint, ping_timeout);

    match query_master_list(endpoint, list_timeout) {
        Ok(raw_entries) => {
            let entries: Vec<ServerEntry> = raw_entries
                .into_iter()
                .map(|m| server_entry_from_master(m, label, endpoint, ping_ms))
                .collect();
            (
                RelayStatus {
                    label: label.to_owned(),
                    endpoint: endpoint.to_owned(),
                    ping_ms,
                    server_count: entries.len(),
                    online: ping_ms.is_some() || !entries.is_empty(),
                    last_error: None,
                },
                entries,
            )
        }
        Err(err) => (
            RelayStatus {
                label: label.to_owned(),
                endpoint: endpoint.to_owned(),
                ping_ms,
                server_count: 0,
                online: ping_ms.is_some(),
                last_error: Some(err.to_string()),
            },
            Vec::new(),
        ),
    }
}
