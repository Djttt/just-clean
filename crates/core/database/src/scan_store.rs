//! `scan_tasks` / `scan_roots` / `file_entries` 的持久化（Sprint 1「扫描结果入库」）。
//!
//! 写入路径：建任务行(queued) → 逐条授权根目录 → 批量事务写文件行 →
//! 结束时 UPDATE 状态与统计。行 id 用 UUIDv4，与 §5.3 的 TEXT 主键一致。

use rusqlite::{params, Connection};

/// 一行 `file_entries` 的写入输入（id 由 [`insert_files_batch`] 自动生成）。
#[derive(Debug, Clone)]
pub struct FileEntryRow {
    pub path: String,
    pub name: String,
    pub extension: Option<String>,
    pub mime_type: Option<String>,
    pub file_type: String,
    pub size_bytes: i64,
    pub created_at: Option<i64>,
    pub modified_at: Option<i64>,
    pub accessed_at: Option<i64>,
    pub device_id: Option<String>,
    pub file_id: Option<String>,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub is_hidden: bool,
}

/// `scan_tasks` 的读取视图（统计核对用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanTaskRow {
    pub id: String,
    pub status: String,
    pub files_scanned: i64,
    pub bytes_scanned: i64,
    pub errors_count: i64,
}

/// 新建扫描任务行。`scan_type` 固定为 `manual`（Sprint 1 只有手动扫描）。
pub fn insert_scan_task(
    conn: &Connection,
    id: &str,
    status: &str,
    started_at: Option<i64>,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO scan_tasks (id, status, scan_type, started_at, created_at)
         VALUES (?1, ?2, 'manual', ?3, ?4)",
        params![id, status, started_at, now],
    )?;
    Ok(())
}

/// 记录一个授权扫描根目录。
pub fn insert_scan_root(
    conn: &Connection,
    scan_task_id: &str,
    root_path: &str,
    permission_status: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO scan_roots (id, scan_task_id, root_path, permission_status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            uuid::Uuid::new_v4().to_string(),
            scan_task_id,
            root_path,
            permission_status,
            now
        ],
    )?;
    Ok(())
}

/// 一批文件行写入 = 一个事务（Claude.md §3.3「批量事务」）。
pub fn insert_files_batch(
    conn: &mut Connection,
    scan_task_id: &str,
    rows: &[FileEntryRow],
    now: i64,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO file_entries (
                 id, scan_task_id, path, name, extension, mime_type, file_type,
                 size_bytes, created_at, modified_at, accessed_at,
                 device_id, file_id, is_directory, is_symlink, is_hidden,
                 scan_status, created_record_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,'indexed',?17)",
        )?;
        for r in rows {
            stmt.execute(params![
                uuid::Uuid::new_v4().to_string(),
                scan_task_id,
                r.path,
                r.name,
                r.extension,
                r.mime_type,
                r.file_type,
                r.size_bytes,
                r.created_at,
                r.modified_at,
                r.accessed_at,
                r.device_id,
                r.file_id,
                r.is_directory,
                r.is_symlink,
                r.is_hidden,
                now,
            ])?;
        }
    }
    tx.commit()
}

/// 任务真正开始执行时补写 `started_at`。
pub fn insert_scan_task_started(
    conn: &Connection,
    id: &str,
    started_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE scan_tasks SET started_at = ?2 WHERE id = ?1",
        params![id, started_at],
    )?;
    Ok(())
}

/// `scan_tasks` 收尾：状态 + 统计 + 完成时间。
#[allow(clippy::too_many_arguments)]
pub fn finish_scan_task(
    conn: &Connection,
    id: &str,
    status: &str,
    files_scanned: i64,
    bytes_scanned: i64,
    errors_count: i64,
    completed_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE scan_tasks
         SET status = ?2, files_scanned = ?3, bytes_scanned = ?4,
             errors_count = ?5, completed_at = ?6
         WHERE id = ?1",
        params![
            id,
            status,
            files_scanned,
            bytes_scanned,
            errors_count,
            completed_at
        ],
    )?;
    Ok(())
}

/// 读取任务行（含统计），不存在返回 None。
pub fn fetch_scan_task(conn: &Connection, id: &str) -> rusqlite::Result<Option<ScanTaskRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, status, files_scanned, bytes_scanned, errors_count
         FROM scan_tasks WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], |r| {
        Ok(ScanTaskRow {
            id: r.get(0)?,
            status: r.get(1)?,
            files_scanned: r.get(2)?,
            bytes_scanned: r.get(3)?,
            errors_count: r.get(4)?,
        })
    })?;
    rows.next().transpose()
}

/// 该任务已入库的文件行数。
pub fn count_file_entries(conn: &Connection, scan_task_id: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM file_entries WHERE scan_task_id = ?1",
        params![scan_task_id],
        |r| r.get(0),
    )
}

/// 该任务登记的授权根目录数。
pub fn count_scan_roots(conn: &Connection, scan_task_id: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM scan_roots WHERE scan_task_id = ?1",
        params![scan_task_id],
        |r| r.get(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{migrate, open_in_memory};

    fn row(name: &str, file_type: &str, size: i64) -> FileEntryRow {
        FileEntryRow {
            path: format!("/root/{name}"),
            name: name.to_string(),
            extension: None,
            mime_type: None,
            file_type: file_type.to_string(),
            size_bytes: size,
            created_at: None,
            modified_at: Some(1_700_000_000_000),
            accessed_at: None,
            device_id: Some("42".into()),
            file_id: Some("7".into()),
            is_directory: false,
            is_symlink: false,
            is_hidden: name.starts_with('.'),
        }
    }

    #[test]
    fn scan_lifecycle_persists() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        insert_scan_task(&conn, "t1", "queued", None, 100).unwrap();
        insert_scan_root(&conn, "t1", "/root", "granted", 100).unwrap();

        let rows = vec![
            row("a.txt", "document", 10),
            row(".hidden", "other", 1),
            row("sub", "directory", 0),
        ];
        insert_files_batch(&mut conn, "t1", &rows, 101).unwrap();
        // 第二批验证可重复调用（各自独立事务）。
        insert_files_batch(&mut conn, "t1", &[row("b.jpg", "image", 20)], 102).unwrap();

        finish_scan_task(&conn, "t1", "completed", 3, 31, 0, 103).unwrap();

        let task = fetch_scan_task(&conn, "t1").unwrap().unwrap();
        assert_eq!(task.status, "completed");
        assert_eq!(task.files_scanned, 3);
        assert_eq!(task.bytes_scanned, 31);
        assert_eq!(count_file_entries(&conn, "t1").unwrap(), 4);
        assert_eq!(count_scan_roots(&conn, "t1").unwrap(), 1);
    }

    #[test]
    fn file_entry_ids_are_unique_and_flags_roundtrip() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        insert_scan_task(&conn, "t1", "queued", None, 1).unwrap();
        let rows = vec![row("x.dat", "file", 5), row("x.dat", "file", 5)];
        insert_files_batch(&mut conn, "t1", &rows, 2).unwrap();

        let n_distinct: i64 = conn
            .query_row("SELECT COUNT(DISTINCT id) FROM file_entries", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n_distinct, 2, "同名文件行也必须有独立 UUID 主键");

        let hidden: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_entries WHERE is_hidden = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hidden, 0);
    }

    #[test]
    fn device_and_file_id_columns_are_not_swapped() {
        // Sprint 2 抓到过回归：列清单与参数顺序错位导致 dev/ino 互换。
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        insert_scan_task(&conn, "t1", "queued", None, 1).unwrap();
        let mut r = row("x.dat", "file", 5);
        r.device_id = Some("DEV-9".into());
        r.file_id = Some("INO-77".into());
        insert_files_batch(&mut conn, "t1", &[r], 2).unwrap();
        let (dev, ino): (String, String) = conn
            .query_row(
                "SELECT device_id, file_id FROM file_entries WHERE name='x.dat'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(dev, "DEV-9");
        assert_eq!(ino, "INO-77");
    }

    #[test]
    fn fk_violation_is_rejected() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        // 没有 scan_tasks 行 → file_entries 外键约束应拒绝。
        let res = insert_files_batch(&mut conn, "ghost-task", &[row("a", "file", 1)], 1);
        assert!(res.is_err());
    }
}
