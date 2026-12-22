use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS file_hash (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    sha256 TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cleanup_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    time TEXT NOT NULL,
    target TEXT NOT NULL,
    removed_json TEXT NOT NULL,
    count INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

#[derive(Debug, Clone, PartialEq)]
pub struct CleanupLogEntry {
    pub time: String,
    pub target: String,
    pub removed: Vec<String>,
    pub count: usize,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn cached_hashes(&self, keys: &[(String, u64, i64)]) -> HashMap<String, String> {
        let mut found = HashMap::new();
        let Ok(mut stmt) = self
            .conn
            .prepare_cached("SELECT size, mtime_ns, sha256 FROM file_hash WHERE path = ?1")
        else {
            return found;
        };
        for (path, size, mtime) in keys {
            let row = stmt
                .query_row(params![path], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .optional();
            if let Ok(Some((s, m, hash))) = row
                && s as u64 == *size
                && m == *mtime
            {
                found.insert(path.clone(), hash);
            }
        }
        found
    }

    pub fn put_hashes(&mut self, rows: &[(String, u64, i64, String)]) -> rusqlite::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO file_hash (path, size, mtime_ns, sha256) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path) DO UPDATE SET size = excluded.size,
                     mtime_ns = excluded.mtime_ns, sha256 = excluded.sha256",
            )?;
            for (path, size, mtime, hash) in rows {
                stmt.execute(params![path, *size as i64, mtime, hash])?;
            }
        }
        tx.commit()
    }

    pub fn log_cleanup(&self, target: &str, removed: &[String]) -> rusqlite::Result<()> {
        let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let json = serde_json::to_string(removed).unwrap_or_else(|_| "[]".into());
        self.conn.execute(
            "INSERT INTO cleanup_log (time, target, removed_json, count) VALUES (?1, ?2, ?3, ?4)",
            params![time, target, json, removed.len() as i64],
        )?;
        Ok(())
    }

    pub fn recent_cleanups(&self, limit: usize) -> rusqlite::Result<Vec<CleanupLogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT time, target, removed_json, count FROM cleanup_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let json: String = r.get(2)?;
            Ok(CleanupLogEntry {
                time: r.get(0)?,
                target: r.get(1)?,
                removed: serde_json::from_str(&json).unwrap_or_default(),
                count: r.get::<_, i64>(3)? as usize,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_cache_requires_same_size_and_mtime() {
        let mut store = Store::open_in_memory().unwrap();
        store
            .put_hashes(&[("c:\\a.txt".into(), 10, 100, "aa".into())])
            .unwrap();
        let hit = store.cached_hashes(&[("c:\\a.txt".into(), 10, 100)]);
        assert_eq!(hit.get("c:\\a.txt").map(String::as_str), Some("aa"));
        assert!(
            store
                .cached_hashes(&[("c:\\a.txt".into(), 11, 100)])
                .is_empty()
        );
        assert!(
            store
                .cached_hashes(&[("c:\\a.txt".into(), 10, 101)])
                .is_empty()
        );
        assert!(
            store
                .cached_hashes(&[("c:\\b.txt".into(), 10, 100)])
                .is_empty()
        );
    }

    #[test]
    fn put_hashes_overwrites_existing_row() {
        let mut store = Store::open_in_memory().unwrap();
        store
            .put_hashes(&[("k".into(), 1, 1, "old".into())])
            .unwrap();
        store
            .put_hashes(&[("k".into(), 2, 2, "new".into())])
            .unwrap();
        let hit = store.cached_hashes(&[("k".into(), 2, 2)]);
        assert_eq!(hit.get("k").map(String::as_str), Some("new"));
    }

    #[test]
    fn cleanup_log_returns_newest_first() {
        let store = Store::open_in_memory().unwrap();
        store.log_cleanup("D:\\a", &["x.txt".into()]).unwrap();
        store
            .log_cleanup("D:\\b", &["y.txt".into(), "z.txt".into()])
            .unwrap();
        let entries = store.recent_cleanups(10).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].target, "D:\\b");
        assert_eq!(entries[0].count, 2);
        assert_eq!(
            entries[0].removed,
            vec!["y.txt".to_string(), "z.txt".to_string()]
        );
        assert_eq!(entries[0].time.len(), "2026-12-22 10:00:00".len());
    }

    #[test]
    fn open_creates_file_and_parent_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("plcpak.db");
        let mut store = Store::open(&path).unwrap();
        store.put_hashes(&[("k".into(), 1, 1, "h".into())]).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.cached_hashes(&[("k".into(), 1, 1)]).len(), 1);
    }
}
