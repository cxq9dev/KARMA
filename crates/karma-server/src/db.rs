//! Embedded SQLite persistence layer (`rusqlite` bundled, WAL mode, schema migrations).
//!
//! Stores players, inventories, owned vehicles, and generic namespaced `server_kv` records
//! using strictly parameterized queries and transactional writes.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA_VERSION_V1: i64 = 1;
const SCHEMA_VERSION_V2: i64 = 2;

#[inline]
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
pub fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Persistent player profile row (`players` table).
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerRecord {
    pub player_uid: String,
    pub display_name: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub banned: bool,
    pub ban_reason: String,
    pub role: String,
    pub cash: i64,
    pub bank: i64,
    pub xp: i64,
    pub level: i64,
    pub last_x: f64,
    pub last_y: f64,
    pub last_z: f64,
    pub last_heading: f64,
    pub model_hash: u64,
    pub outfit_json: String,
    pub kv_json: String,
}

/// Persistent inventory stack (`inventory` table).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryItem {
    pub player_uid: String,
    pub item_id: String,
    pub label: String,
    pub qty: i64,
    pub metadata_json: String,
    pub updated_at: i64,
}

/// Persistent owned vehicle row (`vehicles` table).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleRecord {
    pub veh_uid: String,
    pub owner_uid: String,
    pub model_hash: u64,
    pub plate: String,
    pub primary_rgb: i64,
    pub secondary_rgb: i64,
    pub mods_json: String,
    pub stored: bool,
    pub garage_name: String,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
}

/// Embedded SQLite handle owned by the dedicated server.
pub struct ServerDb {
    conn: Connection,
}

impl ServerDb {
    /// Opens or creates a WAL-mode SQLite database at `path` and runs all pending migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating DB directory {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening SQLite database {}", path.display()))?;
        Self::init_connection(conn)
    }

    /// Opens an ephemeral in-memory SQLite database (ideal for unit/integration tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("opening in-memory SQLite DB")?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .context("configuring SQLite PRAGMAs")?;

        let mut db = Self { conn };
        db.run_migrations()?;
        Ok(db)
    }

    fn run_migrations(&mut self) -> Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at INTEGER NOT NULL
                );",
            )
            .context("creating schema_migrations table")?;

        let current: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .context("querying schema version")?;

        if current < SCHEMA_VERSION_V1 {
            let tx = self
                .conn
                .transaction()
                .context("starting migration v1 transaction")?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS players (
                    player_uid TEXT PRIMARY KEY,
                    display_name TEXT NOT NULL,
                    first_seen INTEGER NOT NULL,
                    last_seen INTEGER NOT NULL,
                    banned INTEGER NOT NULL DEFAULT 0,
                    ban_reason TEXT NOT NULL DEFAULT '',
                    role TEXT NOT NULL DEFAULT 'player',
                    cash INTEGER NOT NULL DEFAULT 0,
                    bank INTEGER NOT NULL DEFAULT 0,
                    xp INTEGER NOT NULL DEFAULT 0,
                    level INTEGER NOT NULL DEFAULT 1,
                    last_x REAL NOT NULL DEFAULT 0.0,
                    last_y REAL NOT NULL DEFAULT 0.0,
                    last_z REAL NOT NULL DEFAULT 0.0,
                    last_heading REAL NOT NULL DEFAULT 0.0,
                    model_hash INTEGER NOT NULL DEFAULT 0,
                    outfit_json TEXT NOT NULL DEFAULT '{}',
                    kv_json TEXT NOT NULL DEFAULT '{}'
                );

                CREATE TABLE IF NOT EXISTS inventory (
                    player_uid TEXT NOT NULL,
                    item_id TEXT NOT NULL,
                    label TEXT NOT NULL,
                    qty INTEGER NOT NULL DEFAULT 0,
                    metadata_json TEXT NOT NULL DEFAULT '{}',
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (player_uid, item_id),
                    FOREIGN KEY (player_uid) REFERENCES players(player_uid) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS vehicles (
                    veh_uid TEXT PRIMARY KEY,
                    owner_uid TEXT NOT NULL,
                    model_hash INTEGER NOT NULL,
                    plate TEXT NOT NULL DEFAULT '',
                    primary_rgb INTEGER NOT NULL DEFAULT 0,
                    secondary_rgb INTEGER NOT NULL DEFAULT 0,
                    mods_json TEXT NOT NULL DEFAULT '{}',
                    stored INTEGER NOT NULL DEFAULT 1,
                    garage_name TEXT NOT NULL DEFAULT 'main',
                    pos_x REAL NOT NULL DEFAULT 0.0,
                    pos_y REAL NOT NULL DEFAULT 0.0,
                    pos_z REAL NOT NULL DEFAULT 0.0,
                    FOREIGN KEY (owner_uid) REFERENCES players(player_uid) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_vehicles_owner ON vehicles(owner_uid);

                CREATE TABLE IF NOT EXISTS server_kv (
                    namespace TEXT NOT NULL,
                    key TEXT NOT NULL,
                    value_json TEXT NOT NULL DEFAULT 'null',
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (namespace, key)
                );",
            )
            .context("applying schema v1 DDL")?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![SCHEMA_VERSION_V1, unix_now_secs()],
            )
            .context("recording schema migration v1")?;
            tx.commit().context("committing migration v1")?;
        }
        if current < SCHEMA_VERSION_V2 {
            let tx = self
                .conn
                .transaction()
                .context("starting migration v2 transaction")?;
            tx.execute_batch(
                "ALTER TABLE players ADD COLUMN last_ip TEXT NOT NULL DEFAULT '';
                 ALTER TABLE players ADD COLUMN password_salt TEXT NOT NULL DEFAULT '';
                 ALTER TABLE players ADD COLUMN password_hash TEXT NOT NULL DEFAULT '';
                 CREATE TABLE IF NOT EXISTS banned_ips (
                     ip TEXT PRIMARY KEY,
                     reason TEXT NOT NULL DEFAULT '',
                     banned_at INTEGER NOT NULL
                 );",
            )
            .context("applying schema v2 DDL")?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![SCHEMA_VERSION_V2, unix_now_secs()],
            )
            .context("recording schema migration v2")?;
            tx.commit().context("committing migration v2")?;
        }
        Ok(())
    }

    /// Returns the highest applied schema migration version.
    pub fn schema_version(&self) -> Result<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .context("reading schema version")
    }

    /// Fetches a player profile by `player_uid`, or `None` if never seen.
    pub fn get_player(&self, player_uid: &str) -> Result<Option<PlayerRecord>> {
        self.conn
            .query_row(
                "SELECT player_uid, display_name, first_seen, last_seen, banned, ban_reason,
                        role, cash, bank, xp, level, last_x, last_y, last_z, last_heading,
                        model_hash, outfit_json, kv_json
                 FROM players WHERE player_uid = ?1",
                params![player_uid],
                row_to_player,
            )
            .optional()
            .context("fetching player record")
    }

    /// Loads an existing player profile or creates a brand-new row in one transaction.
    /// Returns `(record, is_first_join)`.
    pub fn upsert_player_login(
        &mut self,
        player_uid: &str,
        display_name: &str,
    ) -> Result<(PlayerRecord, bool)> {
        let now = unix_now_secs();
        let clean_name = if display_name.trim().is_empty() {
            "Player"
        } else {
            display_name.trim()
        };
        let tx = self.conn.transaction().context("starting login tx")?;
        let existing: Option<PlayerRecord> = tx
            .query_row(
                "SELECT player_uid, display_name, first_seen, last_seen, banned, ban_reason,
                        role, cash, bank, xp, level, last_x, last_y, last_z, last_heading,
                        model_hash, outfit_json, kv_json
                 FROM players WHERE player_uid = ?1",
                params![player_uid],
                row_to_player,
            )
            .optional()
            .context("checking existing player on login")?;

        let (rec, is_new) = if let Some(mut rec) = existing {
            rec.display_name = clean_name.to_owned();
            rec.last_seen = now;
            tx.execute(
                "UPDATE players SET display_name = ?1, last_seen = ?2 WHERE player_uid = ?3",
                params![rec.display_name, rec.last_seen, rec.player_uid],
            )
            .context("updating player last_seen")?;
            (rec, false)
        } else {
            let rec = PlayerRecord {
                player_uid: player_uid.to_owned(),
                display_name: clean_name.to_owned(),
                first_seen: now,
                last_seen: now,
                banned: false,
                ban_reason: String::new(),
                role: "player".to_owned(),
                cash: 0,
                bank: 0,
                xp: 0,
                level: 1,
                last_x: 0.0,
                last_y: 0.0,
                last_z: 0.0,
                last_heading: 0.0,
                model_hash: 0,
                outfit_json: "{}".to_owned(),
                kv_json: "{}".to_owned(),
            };
            tx.execute(
                "INSERT INTO players (
                    player_uid, display_name, first_seen, last_seen, banned, ban_reason,
                    role, cash, bank, xp, level, last_x, last_y, last_z, last_heading,
                    model_hash, outfit_json, kv_json
                 ) VALUES (?1, ?2, ?3, ?4, 0, '', ?5, ?6, ?7, ?8, ?9, 0.0, 0.0, 0.0, 0.0, 0, '{}', '{}')",
                params![
                    rec.player_uid,
                    rec.display_name,
                    rec.first_seen,
                    rec.last_seen,
                    rec.role,
                    rec.cash,
                    rec.bank,
                    rec.xp,
                    rec.level,
                ],
            )
            .context("inserting new player record")?;
            (rec, true)
        };
        tx.commit().context("committing login tx")?;
        Ok((rec, is_new))
    }

    /// Saves one player record inside a transaction.
    pub fn save_player(&mut self, rec: &PlayerRecord) -> Result<()> {
        self.save_players_batch(std::slice::from_ref(rec))
    }

    /// Batch-saves all active players atomically inside a single SQLite transaction.
    pub fn save_players_batch(&mut self, records: &[PlayerRecord]) -> Result<()> {
        if records.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().context("starting autosave tx")?;
        {
            let mut stmt = tx
                .prepare(
                    "UPDATE players SET
                        display_name = ?1,
                        last_seen = ?2,
                        role = ?3,
                        cash = ?4,
                        bank = ?5,
                        xp = ?6,
                        level = ?7,
                        last_x = ?8,
                        last_y = ?9,
                        last_z = ?10,
                        last_heading = ?11,
                        model_hash = ?12,
                        outfit_json = ?13,
                        kv_json = ?14
                     WHERE player_uid = ?15",
                )
                .context("preparing batch player save")?;
            for rec in records {
                stmt.execute(params![
                    rec.display_name,
                    rec.last_seen,
                    rec.role,
                    rec.cash,
                    rec.bank,
                    rec.xp,
                    rec.level,
                    finite_or_zero(rec.last_x),
                    finite_or_zero(rec.last_y),
                    finite_or_zero(rec.last_z),
                    finite_or_zero(rec.last_heading),
                    rec.model_hash as i64,
                    rec.outfit_json,
                    rec.kv_json,
                    rec.player_uid,
                ])
                .with_context(|| format!("saving player {}", rec.player_uid))?;
            }
        }
        tx.commit().context("committing autosave tx")?;
        Ok(())
    }

    /// Updates a player's cash and bank balances atomically.
    pub fn set_player_money(&mut self, player_uid: &str, cash: i64, bank: i64) -> Result<()> {
        let clamped_cash = cash.max(0);
        let clamped_bank = bank.max(0);
        self.conn
            .execute(
                "UPDATE players SET cash = ?1, bank = ?2, last_seen = ?3 WHERE player_uid = ?4",
                params![clamped_cash, clamped_bank, unix_now_secs(), player_uid],
            )
            .context("updating player money")?;
        Ok(())
    }

    /// Adds signed `delta` to a player's cash (clamped `>= 0`) and returns `(cash, bank)`.
    pub fn give_player_money(&mut self, player_uid: &str, delta: i64) -> Result<(i64, i64)> {
        let tx = self.conn.transaction().context("starting give_money tx")?;
        let (cur_cash, cur_bank): (i64, i64) = tx
            .query_row(
                "SELECT cash, bank FROM players WHERE player_uid = ?1",
                params![player_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .context("reading player money")?
            .unwrap_or((0, 0));
        let next_cash = cur_cash.saturating_add(delta).max(0);
        tx.execute(
            "UPDATE players SET cash = ?1, last_seen = ?2 WHERE player_uid = ?3",
            params![next_cash, unix_now_secs(), player_uid],
        )
        .context("updating player cash")?;
        tx.commit().context("committing give_money tx")?;
        Ok((next_cash, cur_bank))
    }

    /// Sets or clears a player's ban status (creating a tombstone row if `player_uid` was offline/unseen).
    pub fn set_player_ban(&mut self, player_uid: &str, banned: bool, reason: &str) -> Result<()> {
        let now = unix_now_secs();
        let tx = self.conn.transaction().context("starting ban tx")?;
        let updated = tx
            .execute(
                "UPDATE players SET banned = ?1, ban_reason = ?2, last_seen = ?3 WHERE player_uid = ?4",
                params![i64::from(banned), reason.trim(), now, player_uid],
            )
            .context("updating player ban")?;
        if updated == 0 && banned {
            tx.execute(
                "INSERT INTO players (player_uid, display_name, first_seen, last_seen, banned, ban_reason)
                 VALUES (?1, ?2, ?3, ?3, 1, ?4)",
                params![player_uid, player_uid, now, reason.trim()],
            )
            .context("inserting offline ban record")?;
        }
        tx.commit().context("committing ban tx")?;
        Ok(())
    }

    /// Updates a player's permission role (e.g. `"player"`, `"mod"`, `"admin"`).
    pub fn set_player_role(&mut self, player_uid: &str, role: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE players SET role = ?1 WHERE player_uid = ?2",
                params![role.trim(), player_uid],
            )
            .context("updating player role")?;
        Ok(())
    }

    /// Records the most recent IP address seen for `player_uid` (for admin `banip` lookups).
    pub fn set_player_last_ip(&mut self, player_uid: &str, ip: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE players SET last_ip = ?1 WHERE player_uid = ?2",
                params![ip.trim(), player_uid],
            )
            .context("updating player last_ip")?;
        Ok(())
    }

    /// Returns the last recorded IP address for `player_uid` if present and non-empty.
    pub fn get_player_last_ip(&self, player_uid: &str) -> Result<Option<String>> {
        let ip: Option<String> = self
            .conn
            .query_row(
                "SELECT last_ip FROM players WHERE player_uid = ?1",
                params![player_uid],
                |row| row.get(0),
            )
            .optional()
            .context("querying player last_ip")?;
        Ok(ip.filter(|s| !s.trim().is_empty()))
    }

    /// Persists an IP ban entry in `banned_ips`.
    pub fn ban_ip(&mut self, ip: &str, reason: &str) -> Result<()> {
        let clean_ip = ip.trim();
        self.conn
            .execute(
                "INSERT INTO banned_ips (ip, reason, banned_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(ip) DO UPDATE SET
                    reason = excluded.reason,
                    banned_at = excluded.banned_at",
                params![clean_ip, reason.trim(), unix_now_secs()],
            )
            .context("inserting IP ban")?;
        Ok(())
    }

    /// Removes an IP ban entry from `banned_ips`. Returns `true` if a row was removed.
    pub fn unban_ip(&mut self, ip: &str) -> Result<bool> {
        let n = self
            .conn
            .execute("DELETE FROM banned_ips WHERE ip = ?1", params![ip.trim()])
            .context("removing IP ban")?;
        Ok(n > 0)
    }

    /// Returns `Some(reason)` if `ip` is present in `banned_ips`, or `None` otherwise.
    pub fn is_ip_banned(&self, ip: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT reason FROM banned_ips WHERE ip = ?1",
                params![ip.trim()],
                |row| row.get(0),
            )
            .optional()
            .context("querying banned_ips")
    }

    /// Returns `Some((salt, hash_hex))` if `player_uid` has registered an account password.
    pub fn get_player_auth(&self, player_uid: &str) -> Result<Option<(String, String)>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT password_salt, password_hash FROM players WHERE player_uid = ?1",
                params![player_uid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .context("querying player account auth")?;
        Ok(row.filter(|(s, h)| !s.is_empty() && !h.is_empty()))
    }

    /// Stores salted password hash credentials for `player_uid`.
    pub fn set_player_auth(&mut self, player_uid: &str, salt: &str, hash_hex: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE players SET password_salt = ?1, password_hash = ?2 WHERE player_uid = ?3",
                params![salt, hash_hex, player_uid],
            )
            .context("updating player account auth")?;
        Ok(())
    }

    /// Lists all inventory stacks owned by `player_uid` with `qty > 0`.
    pub fn inventory_list(&self, player_uid: &str) -> Result<Vec<InventoryItem>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT player_uid, item_id, label, qty, metadata_json, updated_at
                 FROM inventory WHERE player_uid = ?1 AND qty > 0 ORDER BY item_id ASC",
            )
            .context("preparing inventory_list")?;
        let rows = stmt
            .query_map(params![player_uid], |row| {
                Ok(InventoryItem {
                    player_uid: row.get(0)?,
                    item_id: row.get(1)?,
                    label: row.get(2)?,
                    qty: row.get(3)?,
                    metadata_json: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })
            .context("querying inventory_list")?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Returns the quantity of `item_id` held by `player_uid` (`0` if absent).
    pub fn inventory_count(&self, player_uid: &str, item_id: &str) -> Result<i64> {
        Ok(self
            .conn
            .query_row(
                "SELECT qty FROM inventory WHERE player_uid = ?1 AND item_id = ?2",
                params![player_uid, item_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .context("querying inventory_count")?
            .unwrap_or(0)
            .max(0))
    }

    /// Adds `qty` (`> 0`) of `item_id` to `player_uid`'s inventory, returning the new quantity.
    pub fn inventory_add(
        &mut self,
        player_uid: &str,
        item_id: &str,
        label: &str,
        qty: i64,
        metadata_json: &str,
    ) -> Result<i64> {
        if qty <= 0 {
            return self.inventory_count(player_uid, item_id);
        }
        let now = unix_now_secs();
        let clean_label = if label.trim().is_empty() {
            item_id
        } else {
            label.trim()
        };
        let clean_meta = if metadata_json.trim().is_empty() {
            "{}"
        } else {
            metadata_json.trim()
        };
        let tx = self.conn.transaction().context("starting inv add tx")?;
        tx.execute(
            "INSERT INTO inventory (player_uid, item_id, label, qty, metadata_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(player_uid, item_id) DO UPDATE SET
                label = excluded.label,
                qty = inventory.qty + excluded.qty,
                metadata_json = excluded.metadata_json,
                updated_at = excluded.updated_at",
            params![player_uid, item_id, clean_label, qty, clean_meta, now],
        )
        .context("upserting inventory item")?;
        let new_qty: i64 = tx
            .query_row(
                "SELECT qty FROM inventory WHERE player_uid = ?1 AND item_id = ?2",
                params![player_uid, item_id],
                |row| row.get(0),
            )
            .context("reading updated inventory qty")?;
        tx.commit().context("committing inv add tx")?;
        Ok(new_qty)
    }

    /// Removes `qty` (`> 0`) of `item_id` from `player_uid` if sufficient stock exists.
    /// Returns `true` if removed, `false` if player lacks enough items.
    pub fn inventory_remove(
        &mut self,
        player_uid: &str,
        item_id: &str,
        qty: i64,
    ) -> Result<bool> {
        if qty <= 0 {
            return Ok(false);
        }
        let tx = self.conn.transaction().context("starting inv remove tx")?;
        let cur: Option<i64> = tx
            .query_row(
                "SELECT qty FROM inventory WHERE player_uid = ?1 AND item_id = ?2",
                params![player_uid, item_id],
                |row| row.get(0),
            )
            .optional()
            .context("reading inventory qty for removal")?;
        let Some(have) = cur else {
            return Ok(false);
        };
        if have < qty {
            return Ok(false);
        }
        let rem = have - qty;
        if rem == 0 {
            tx.execute(
                "DELETE FROM inventory WHERE player_uid = ?1 AND item_id = ?2",
                params![player_uid, item_id],
            )
            .context("deleting depleted inventory item")?;
        } else {
            tx.execute(
                "UPDATE inventory SET qty = ?1, updated_at = ?2 WHERE player_uid = ?3 AND item_id = ?4",
                params![rem, unix_now_secs(), player_uid, item_id],
            )
            .context("decrementing inventory qty")?;
        }
        tx.commit().context("committing inv remove tx")?;
        Ok(true)
    }

    /// Lists all persistent vehicles owned by `owner_uid`.
    pub fn vehicles_list(&self, owner_uid: &str) -> Result<Vec<VehicleRecord>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT veh_uid, owner_uid, model_hash, plate, primary_rgb, secondary_rgb,
                        mods_json, stored, garage_name, pos_x, pos_y, pos_z
                 FROM vehicles WHERE owner_uid = ?1 ORDER BY veh_uid ASC",
            )
            .context("preparing vehicles_list")?;
        let rows = stmt
            .query_map(params![owner_uid], |row| {
                Ok(VehicleRecord {
                    veh_uid: row.get(0)?,
                    owner_uid: row.get(1)?,
                    model_hash: row.get::<_, i64>(2)? as u64,
                    plate: row.get(3)?,
                    primary_rgb: row.get(4)?,
                    secondary_rgb: row.get(5)?,
                    mods_json: row.get(6)?,
                    stored: row.get::<_, i64>(7)? != 0,
                    garage_name: row.get(8)?,
                    pos_x: row.get(9)?,
                    pos_y: row.get(10)?,
                    pos_z: row.get(11)?,
                })
            })
            .context("querying vehicles_list")?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Grants a new owned vehicle to `owner_uid` and persists it in `vehicles`.
    pub fn vehicles_give(
        &mut self,
        owner_uid: &str,
        model_hash: u64,
        plate: &str,
        garage_name: &str,
    ) -> Result<VehicleRecord> {
        let seq: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM vehicles", [], |row| row.get(0))
            .unwrap_or(0)
            + 1;
        let now_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let veh_uid = format!("veh_{:08x}_{}", (now_ns & 0xFFFF_FFFF) as u32, seq);
        let clean_plate = if plate.trim().is_empty() {
            format!("MNY{:05}", seq % 100_000)
        } else {
            plate.trim().chars().take(8).collect()
        };
        let clean_garage = if garage_name.trim().is_empty() {
            "main"
        } else {
            garage_name.trim()
        };
        let rec = VehicleRecord {
            veh_uid,
            owner_uid: owner_uid.to_owned(),
            model_hash,
            plate: clean_plate,
            primary_rgb: 0,
            secondary_rgb: 0,
            mods_json: "{}".to_owned(),
            stored: true,
            garage_name: clean_garage.to_owned(),
            pos_x: 0.0,
            pos_y: 0.0,
            pos_z: 0.0,
        };
        self.conn
            .execute(
                "INSERT INTO vehicles (
                    veh_uid, owner_uid, model_hash, plate, primary_rgb, secondary_rgb,
                    mods_json, stored, garage_name, pos_x, pos_y, pos_z
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, 0.0, 0.0, 0.0)",
                params![
                    rec.veh_uid,
                    rec.owner_uid,
                    rec.model_hash as i64,
                    rec.plate,
                    rec.primary_rgb,
                    rec.secondary_rgb,
                    rec.mods_json,
                    rec.garage_name,
                ],
            )
            .context("inserting owned vehicle")?;
        Ok(rec)
    }

    /// Reads a JSON value from the generic `server_kv` store.
    pub fn kv_get(&self, namespace: &str, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value_json FROM server_kv WHERE namespace = ?1 AND key = ?2",
                params![namespace, key],
                |row| row.get(0),
            )
            .optional()
            .context("reading server_kv")
    }

    /// Upserts a JSON value into the generic `server_kv` store.
    pub fn kv_set(&mut self, namespace: &str, key: &str, value_json: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO server_kv (namespace, key, value_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(namespace, key) DO UPDATE SET
                    value_json = excluded.value_json,
                    updated_at = excluded.updated_at",
                params![namespace, key, value_json, unix_now_secs()],
            )
            .context("writing server_kv")?;
        Ok(())
    }

    /// Deletes a key from `server_kv`.
    pub fn kv_delete(&mut self, namespace: &str, key: &str) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM server_kv WHERE namespace = ?1 AND key = ?2",
                params![namespace, key],
            )
            .context("deleting server_kv")?;
        Ok(())
    }
}

fn row_to_player(row: &rusqlite::Row<'_>) -> rusqlite::Result<PlayerRecord> {
    Ok(PlayerRecord {
        player_uid: row.get(0)?,
        display_name: row.get(1)?,
        first_seen: row.get(2)?,
        last_seen: row.get(3)?,
        banned: row.get::<_, i64>(4)? != 0,
        ban_reason: row.get(5)?,
        role: row.get(6)?,
        cash: row.get(7)?,
        bank: row.get(8)?,
        xp: row.get(9)?,
        level: row.get(10)?,
        last_x: finite_or_zero(row.get(11)?),
        last_y: finite_or_zero(row.get(12)?),
        last_z: finite_or_zero(row.get(13)?),
        last_heading: finite_or_zero(row.get(14)?),
        model_hash: row.get::<_, i64>(15)? as u64,
        outfit_json: row.get(16)?,
        kv_json: row.get(17)?,
    })
}

/// Pure-Rust FIPS 180-4 SHA-256 digest (zero extra crate dependencies) used for salted account auth.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

/// Generates a per-account 128-bit hex salt for salted SHA-256 account auth.
pub fn generate_password_salt(player_uid: &str) -> String {
    let now_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut seed = Vec::with_capacity(player_uid.len() + 24);
    seed.extend_from_slice(b"karma-acct-salt:");
    seed.extend_from_slice(player_uid.as_bytes());
    seed.extend_from_slice(&now_ns.to_le_bytes());
    let digest = sha256_bytes(&seed);
    bytes_to_hex(&digest[..16])
}

/// Computes an iterated salted SHA-256 hex digest (`2048` rounds) for account passwords.
pub fn hash_account_password(salt: &str, password: &str) -> String {
    let mut buf = Vec::with_capacity(salt.len() + password.len() + 32);
    buf.extend_from_slice(b"karma-acct-v1:");
    buf.extend_from_slice(salt.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(password.as_bytes());
    let mut digest = sha256_bytes(&buf);
    for _ in 0..2047 {
        let mut next = [0u8; 64];
        next[..32].copy_from_slice(&digest);
        let salt_b = salt.as_bytes();
        let copy_n = salt_b.len().min(32);
        next[32..32 + copy_n].copy_from_slice(&salt_b[..copy_n]);
        digest = sha256_bytes(&next[..32 + copy_n]);
    }
    bytes_to_hex(&digest)
}

/// Constant-time hex string equality for password hash verification.
pub fn verify_account_password(salt: &str, password: &str, expected_hex: &str) -> bool {
    let computed = hash_account_password(salt, password);
    let a = computed.as_bytes();
    let b = expected_hex.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
