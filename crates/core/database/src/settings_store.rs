//! `app_settings` 表访问（Claude.md §5.2 表 #14）。
//!
//! 键值均为字符串；语义（如 `ai.cloud_enabled` = "true"/"false"）由调用方约定。
//! Sprint 4 设置页与 Sprint 5 AI 配置共用本模块。

use rusqlite::{params, Connection};

/// 一行设置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    pub key: String,
    pub value: String,
    pub updated_at: i64,
}

/// 读取单个设置；未设置返回 `None`。
pub fn get_setting(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM app_settings WHERE key = ?1")?;
    let mut rows = stmt.query_map(params![key], |r| r.get::<_, String>(0))?;
    rows.next().transpose()
}

/// 写入设置（UPSERT，覆盖旧值）。
pub fn set_setting(conn: &Connection, key: &str, value: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now],
    )?;
    Ok(())
}

/// 全部设置，按 key 排序。
pub fn all_settings(conn: &Connection) -> rusqlite::Result<Vec<SettingRow>> {
    let mut stmt = conn.prepare(
        "SELECT key, value, updated_at FROM app_settings ORDER BY key ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SettingRow {
            key: r.get(0)?,
            value: r.get(1)?,
            updated_at: r.get(2)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{migrate, open_in_memory};

    #[test]
    fn roundtrip_upsert_and_all() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        assert_eq!(get_setting(&conn, "ui.theme").unwrap(), None);

        set_setting(&conn, "scan.default_root", "/home/dj", 100).unwrap();
        set_setting(&conn, "ui.theme", "dark", 101).unwrap();
        assert_eq!(
            get_setting(&conn, "ui.theme").unwrap().as_deref(),
            Some("dark")
        );

        // UPSERT：同 key 覆盖而不是报错/追加。
        set_setting(&conn, "ui.theme", "light", 200).unwrap();
        assert_eq!(
            get_setting(&conn, "ui.theme").unwrap().as_deref(),
            Some("light")
        );

        let all = all_settings(&conn).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].key, "scan.default_root");
        assert_eq!(all[1].key, "ui.theme");
        assert_eq!(all[1].updated_at, 200, "updated_at 随 UPSERT 刷新");
    }
}
