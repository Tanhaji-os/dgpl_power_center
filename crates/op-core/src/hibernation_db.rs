//! SQLite WAL-backed Persistence for App Hibernation Whitelist & Policies
//! Concurrency and ACID protection adhering to DGPL-LAW-DB-001.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HibernationPolicyRecord {
    pub app_identifier: String,
    pub display_name: String,
    pub policy: String,
    pub times_frozen: u64,
    pub last_frozen_at: Option<String>,
    pub created_at: String,
}

#[derive(Clone)]
pub struct HibernationDb {
    conn: Arc<Mutex<Connection>>,
}

impl HibernationDb {
    /// Return the canonical path to hibernation.db
    pub fn get_default_db_path() -> PathBuf {
        let dir = crate::get_config_dir();
        let _ = fs::create_dir_all(&dir);
        dir.join("hibernation.db")
    }

    /// Open or create the default SQLite database with WAL mode enabled
    pub fn open_default() -> Result<Self, String> {
        let path = Self::get_default_db_path();
        Self::open_from_path(&path)
    }

    /// Open database at a specific path (useful for testing or fallback)
    pub fn open_from_path(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let conn = Connection::open(path).map_err(|e| format!("Failed to open SQLite database at {:?}: {}", path, e))?;

        // Enable WAL mode and normal synchronous durability for high performance and zero lockups
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;"
        );

        // Initialize schema
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_hibernation_policies (
                app_identifier TEXT PRIMARY KEY,
                display_name   TEXT NOT NULL,
                policy         TEXT NOT NULL,
                times_frozen   INTEGER DEFAULT 0,
                last_frozen_at TEXT,
                created_at     TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_hib_policy ON app_hibernation_policies(policy);"
        ).map_err(|e| format!("Failed to initialize hibernation schema: {}", e))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Set per-app hibernation policy ('never_freeze', 'auto', 'aggressive')
    pub fn set_policy(&self, app_id: &str, display_name: &str, policy: &str) -> Result<(), String> {
        let id_clean = app_id.trim().to_lowercase();
        if id_clean.len() < 2 {
            return Err("App identifier must be at least 2 characters long".to_string());
        }

        let now = Local::now().format("%Y-%m-%d %H:%M:%S IST").to_string();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());

        conn.execute(
            "INSERT INTO app_hibernation_policies (app_identifier, display_name, policy, times_frozen, created_at)
             VALUES (?1, ?2, ?3, 0, ?4)
             ON CONFLICT(app_identifier) DO UPDATE SET
                display_name = ?2,
                policy = ?3;",
            params![id_clean, display_name.trim(), policy.trim(), now],
        ).map_err(|e| format!("Failed to set hibernation policy for {}: {}", id_clean, e))?;

        Ok(())
    }

    /// Query policy for an application identifier
    pub fn get_policy(&self, app_id: &str) -> Option<String> {
        let id_clean = app_id.trim().to_lowercase();
        if id_clean.is_empty() {
            return None;
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());

        let mut stmt = conn.prepare_cached(
            "SELECT policy FROM app_hibernation_policies WHERE app_identifier = ?1 LIMIT 1"
        ).ok()?;

        let mut rows = stmt.query(params![id_clean]).ok()?;
        if let Some(row) = rows.next().ok()? {
            return row.get::<_, String>(0).ok();
        }
        None
    }

    /// Check if an application is whitelisted (policy == 'never_freeze')
    pub fn is_whitelisted(&self, app_id: &str) -> bool {
        let id_clean = app_id.trim().to_lowercase();
        if id_clean.is_empty() {
            return false;
        }

        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare_cached(
            "SELECT 1 FROM app_hibernation_policies 
             WHERE policy = 'never_freeze' 
               AND (
                 app_identifier = ?1 
                 OR (length(app_identifier) >= 3 AND ?1 LIKE '%' || app_identifier || '%')
                 OR (length(?1) >= 3 AND app_identifier LIKE '%' || ?1 || '%')
                 OR (length(display_name) >= 3 AND ?1 LIKE '%' || lower(display_name) || '%')
                 OR (length(?1) >= 3 AND lower(display_name) LIKE '%' || ?1 || '%')
               ) 
             LIMIT 1"
        ) {
            Ok(s) => s,
            Err(_) => return false,
        };

        if let Ok(mut rows) = stmt.query(params![id_clean]) {
            if let Ok(Some(_)) = rows.next() {
                return true;
            }
        }
        false
    }

    /// Remove an application policy from the database
    pub fn remove_policy(&self, app_id: &str) -> Result<(), String> {
        let id_clean = app_id.trim().to_lowercase();
        if id_clean.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());

        conn.execute(
            "DELETE FROM app_hibernation_policies WHERE app_identifier = ?1",
            params![id_clean],
        ).map_err(|e| format!("Failed to remove policy for {}: {}", id_clean, e))?;

        Ok(())
    }

    /// Retrieve all whitelisted applications ('never_freeze')
    pub fn list_whitelisted(&self) -> Vec<HibernationPolicyRecord> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut records = Vec::new();

        let mut stmt = match conn.prepare_cached(
            "SELECT app_identifier, display_name, policy, times_frozen, last_frozen_at, created_at
             FROM app_hibernation_policies
             WHERE policy = 'never_freeze'
             ORDER BY display_name ASC"
        ) {
            Ok(s) => s,
            Err(_) => return records,
        };

        if let Ok(rows) = stmt.query_map([], |row| {
            Ok(HibernationPolicyRecord {
                app_identifier: row.get(0)?,
                display_name: row.get(1)?,
                policy: row.get(2)?,
                times_frozen: row.get::<_, i64>(3)? as u64,
                last_frozen_at: row.get(4)?,
                created_at: row.get(5)?,
            })
        }) {
            for r in rows.flatten() {
                records.push(r);
            }
        }

        records
    }

    /// Retrieve all registered policies
    pub fn list_all_policies(&self) -> Vec<HibernationPolicyRecord> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut records = Vec::new();

        let mut stmt = match conn.prepare_cached(
            "SELECT app_identifier, display_name, policy, times_frozen, last_frozen_at, created_at
             FROM app_hibernation_policies
             ORDER BY display_name ASC"
        ) {
            Ok(s) => s,
            Err(_) => return records,
        };

        if let Ok(rows) = stmt.query_map([], |row| {
            Ok(HibernationPolicyRecord {
                app_identifier: row.get(0)?,
                display_name: row.get(1)?,
                policy: row.get(2)?,
                times_frozen: row.get::<_, i64>(3)? as u64,
                last_frozen_at: row.get(4)?,
                created_at: row.get(5)?,
            })
        }) {
            for r in rows.flatten() {
                records.push(r);
            }
        }

        records
    }

    /// Record a freeze occurrence for analytics
    pub fn record_freeze_event(&self, app_id: &str, display_name: &str) {
        let id_clean = app_id.trim().to_lowercase();
        if id_clean.is_empty() {
            return;
        }
        let now = Local::now().format("%Y-%m-%d %H:%M:%S IST").to_string();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());

        let _ = conn.execute(
            "INSERT INTO app_hibernation_policies (app_identifier, display_name, policy, times_frozen, last_frozen_at, created_at)
             VALUES (?1, ?2, 'auto', 1, ?3, ?3)
             ON CONFLICT(app_identifier) DO UPDATE SET
                times_frozen = times_frozen + 1,
                last_frozen_at = ?3;",
            params![id_clean, display_name.trim(), now],
        );
    }
}
