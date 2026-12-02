//! SQLite 数据访问与迁移 (Claude.md §5)。
//!
//! Schema 位于仓库根 `migrations/`，以 `include_str!` 内嵌，
//! 版本通过 `PRAGMA user_version` 跟踪；`migrate` 幂等。

pub mod ai_store;
pub mod analysis_store;
pub mod cleanup_store;
pub mod scan_store;
pub mod settings_store;

use std::path::Path;

use rusqlite::Connection;
use thiserror::Error;

/// Latest schema version this crate can apply.
pub const SCHEMA_VERSION: i64 = 3;

/// Migration #1 — full initial schema (Claude.md §5.3).
pub const MIGRATION_001: &str = include_str!("../../../../migrations/001_initial.sql");

/// Migration #2 — Sprint 2 分析查询索引（只加索引，不动表结构）。
pub const MIGRATION_002: &str = include_str!("../../../../migrations/002_analysis_indexes.sql");

/// Migration #3 — Sprint 5 AI 分析查询索引。
pub const MIGRATION_003: &str = include_str!("../../../../migrations/003_ai_indexes.sql");

#[derive(Debug, Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("migration {0} failed: {1}")]
    Migration(i64, rusqlite::Error),
}

/// Open (creating if needed) the database at `path`, applying the
/// connection-level PRAGMAs from Claude.md §5.3.
pub fn open(path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let conn = Connection::open(path)?;
    configure(&conn)?;
    Ok(conn)
}

/// Open an in-memory database (tests).
pub fn open_in_memory() -> Result<Connection, DbError> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<(), DbError> {
    // WAL is skipped on in-memory databases (it has no effect there).
    conn.pragma_update(None, "journal_mode", "WAL").ok();
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

/// Current schema version of `conn`.
pub fn schema_version(conn: &Connection) -> Result<i64, DbError> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?)
}

/// Apply all pending migrations, each in its own transaction.
/// Returns the versions applied (empty when already up to date).
pub fn migrate(conn: &Connection) -> Result<Vec<i64>, DbError> {
    let current = schema_version(conn)?;
    let mut applied = Vec::new();
    for version in (current + 1)..=SCHEMA_VERSION {
        let sql = match version {
            1 => MIGRATION_001,
            2 => MIGRATION_002,
            3 => MIGRATION_003,
            v => {
                return Err(DbError::Migration(
                    v,
                    rusqlite::Error::InvalidParameterName(format!("no migration {v}")),
                ))
            }
        };
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)
            .map_err(|e| DbError::Migration(version, e))?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        applied.push(version);
    }
    Ok(applied)
}

/// Number of user tables currently defined (excludes internal `sqlite_%`).
pub fn table_count(conn: &Connection) -> Result<usize, DbError> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All 13 domain tables + 2 join/member tables from Claude.md §5.2.
    const EXPECTED_TABLES: usize = 15;

    #[test]
    fn migrate_from_scratch_creates_full_schema() {
        let conn = open_in_memory().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 0);
        assert_eq!(migrate(&conn).unwrap(), vec![1, 2, 3]);
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(table_count(&conn).unwrap(), EXPECTED_TABLES);
    }

    #[test]
    fn migrate_is_idempotent() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        assert!(migrate(&conn).unwrap().is_empty());
        assert_eq!(table_count(&conn).unwrap(), EXPECTED_TABLES);
    }

    #[test]
    fn foreign_keys_enforced_after_open() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        // scan_tasks.disk_id references a nonexistent disk → constraint error.
        let res = conn.execute(
            "INSERT INTO scan_tasks (id, disk_id, status, scan_type, created_at)
             VALUES ('t1', 'missing-disk', 'queued', 'full', 1)",
            [],
        );
        assert!(res.is_err(), "foreign_keys pragma should be enforced");
    }

    #[test]
    fn file_database_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!("jc-db-{}", line!()));
        let path = dir.join("nested").join("spacepilot.db");
        {
            let conn = open(&path).unwrap();
            assert_eq!(migrate(&conn).unwrap(), vec![1, 2, 3]);
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('ui.theme', 'dark', 1)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert!(migrate(&conn).unwrap().is_empty());
        assert_eq!(table_count(&conn).unwrap(), EXPECTED_TABLES);
        let v: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'ui.theme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "dark");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
