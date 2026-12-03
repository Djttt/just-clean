//! Sprint 3 清理计划 / 执行记录 / 隔离区的存取（表在 001 已建好）。
//!
//! 约定：所有时间 UTC 毫秒；`status` 取值——
//! plan: pending → confirmed → completed | partial | failed
//! item: pending → quarantined | failed | restored
//! operation: running → completed | partial | failed
//! quarantine: quarantined → restored | purged

use rusqlite::{params, Connection};

use crate::DbError;

/// 候选 + 文件身份（校验用）的连接视图。
#[derive(Debug, Clone)]
pub struct CandidateCheckRow {
    pub candidate_id: String,
    pub file_entry_id: Option<String>,
    pub path: String,
    pub name: String,
    pub category: String,
    pub risk_level: String,
    /// 候选当前状态（pending 才可入计划；quarantined 表示已隔离）。
    pub status: String,
    pub estimated_bytes: i64,
    pub entry_size: i64,
    pub entry_modified_at: Option<i64>,
    pub device_id: Option<String>,
    pub file_id: Option<String>,
}

/// 按文件条目批量更新候选状态（恢复后让候选回到 pending）。
pub fn update_candidates_status_for_entry(
    conn: &Connection,
    file_entry_id: &str,
    status: &str,
) -> usize {
    conn.execute(
        "UPDATE cleanup_candidates SET status = ?1 WHERE file_entry_id = ?2",
        params![status, file_entry_id],
    )
    .unwrap_or(0)
}

/// 候选状态更新为指定值，返回受影响行数。
pub fn update_candidate_status(conn: &Connection, candidate_id: &str, status: &str) -> usize {
    conn.execute(
        "UPDATE cleanup_candidates SET status = ?1 WHERE id = ?2",
        params![status, candidate_id],
    )
    .unwrap_or(0)
}

/// 按任务取全部候选并连接文件身份字段（预览/执行共用）。
pub fn fetch_candidates_for_validation(
    conn: &Connection,
    scan_task_id: &str,
) -> Result<Vec<CandidateCheckRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT cc.id, cc.file_entry_id, fe.path, fe.name, cc.category, cc.risk_level,
                cc.status, cc.estimated_bytes, fe.size_bytes, fe.modified_at, fe.device_id,
                fe.file_id
         FROM cleanup_candidates cc
         JOIN file_entries fe ON cc.file_entry_id = fe.id
         WHERE cc.scan_task_id = ?1
         ORDER BY cc.estimated_bytes DESC",
    )?;
    let rows = stmt.query_map([scan_task_id], |r| {
        Ok(CandidateCheckRow {
            candidate_id: r.get(0)?,
            file_entry_id: r.get(1)?,
            path: r.get(2)?,
            name: r.get(3)?,
            category: r.get(4)?,
            risk_level: r.get(5)?,
            status: r.get(6)?,
            estimated_bytes: r.get(7)?,
            entry_size: r.get(8)?,
            entry_modified_at: r.get(9)?,
            device_id: r.get(10)?,
            file_id: r.get(11)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 清理计划行。
#[derive(Debug, Clone)]
pub struct PlanRow {
    pub id: String,
    pub scan_task_id: String,
    pub status: String,
    pub estimated_bytes: i64,
    pub created_at: i64,
    pub confirmed_at: Option<i64>,
    pub completed_at: Option<i64>,
}

pub fn insert_plan(
    conn: &Connection,
    id: &str,
    scan_task_id: &str,
    status: &str,
    estimated_bytes: i64,
    confirmed_at: Option<i64>,
    now: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO cleanup_plans
            (id, scan_task_id, status, estimated_bytes, confirmation_token_hash,
             created_at, confirmed_at, completed_at)
         VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, NULL)",
        params![id, scan_task_id, status, estimated_bytes, now, confirmed_at],
    )?;
    Ok(())
}

pub fn insert_plan_item(
    conn: &Connection,
    id: &str,
    plan_id: &str,
    candidate_id: &str,
    action_type: &str,
    status: &str,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO cleanup_plan_items (id, plan_id, candidate_id, action_type, status)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, plan_id, candidate_id, action_type, status],
    )?;
    Ok(())
}

pub fn update_plan_item_status(
    conn: &Connection,
    plan_id: &str,
    candidate_id: &str,
    status: &str,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE cleanup_plan_items SET status = ?1 WHERE plan_id = ?2 AND candidate_id = ?3",
        params![status, plan_id, candidate_id],
    )?;
    Ok(())
}

pub fn update_plan_status(
    conn: &Connection,
    plan_id: &str,
    status: &str,
    completed_at: Option<i64>,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE cleanup_plans SET status = ?1, completed_at = ?2 WHERE id = ?3",
        params![status, completed_at, plan_id],
    )?;
    Ok(())
}

pub fn get_plan(conn: &Connection, plan_id: &str) -> Result<Option<PlanRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, scan_task_id, status, estimated_bytes, created_at, confirmed_at, completed_at
         FROM cleanup_plans WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map([plan_id], |r| {
        Ok(PlanRow {
            id: r.get(0)?,
            scan_task_id: r.get(1)?,
            status: r.get(2)?,
            estimated_bytes: r.get(3)?,
            created_at: r.get(4)?,
            confirmed_at: r.get(5)?,
            completed_at: r.get(6)?,
        })
    })?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// 执行记录（操作日志）行。
#[derive(Debug, Clone)]
pub struct OperationRow {
    pub id: String,
    pub plan_id: String,
    pub status: String,
    pub operation_type: String,
    pub requested_bytes: i64,
    pub actual_bytes: i64,
    pub error_message: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
}

pub fn insert_operation(
    conn: &Connection,
    id: &str,
    plan_id: &str,
    operation_type: &str,
    requested_bytes: i64,
    started_at: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO cleanup_operations
            (id, plan_id, status, operation_type, requested_bytes, actual_bytes,
             error_message, started_at, completed_at)
         VALUES (?1, ?2, 'running', ?3, ?4, 0, NULL, ?5, NULL)",
        params![id, plan_id, operation_type, requested_bytes, started_at],
    )?;
    Ok(())
}

pub fn finish_operation(
    conn: &Connection,
    id: &str,
    status: &str,
    actual_bytes: i64,
    error_message: Option<&str>,
    completed_at: i64,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE cleanup_operations
         SET status = ?1, actual_bytes = ?2, error_message = ?3, completed_at = ?4
         WHERE id = ?5",
        params![status, actual_bytes, error_message, completed_at, id],
    )?;
    Ok(())
}

pub fn list_operations(conn: &Connection, limit: i64) -> Result<Vec<OperationRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, plan_id, status, operation_type, requested_bytes, actual_bytes,
                error_message, started_at, completed_at
         FROM cleanup_operations
         ORDER BY started_at DESC, rowid DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(OperationRow {
            id: r.get(0)?,
            plan_id: r.get(1)?,
            status: r.get(2)?,
            operation_type: r.get(3)?,
            requested_bytes: r.get(4)?,
            actual_bytes: r.get(5)?,
            error_message: r.get(6)?,
            started_at: r.get(7)?,
            completed_at: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 隔离区条目行。
#[derive(Debug, Clone)]
pub struct QuarantineRow {
    pub id: String,
    pub operation_id: String,
    pub original_path: String,
    pub quarantine_path: Option<String>,
    pub file_size: i64,
    pub file_hash: Option<String>,
    pub original_file_id: Option<String>,
    pub status: String,
    pub quarantined_at: i64,
    pub expires_at: Option<i64>,
    pub restored_at: Option<i64>,
}

fn row_to_quarantine(r: &rusqlite::Row<'_>) -> rusqlite::Result<QuarantineRow> {
    Ok(QuarantineRow {
        id: r.get(0)?,
        operation_id: r.get(1)?,
        original_path: r.get(2)?,
        quarantine_path: r.get(3)?,
        file_size: r.get(4)?,
        file_hash: r.get(5)?,
        original_file_id: r.get(6)?,
        status: r.get(7)?,
        quarantined_at: r.get(8)?,
        expires_at: r.get(9)?,
        restored_at: r.get(10)?,
    })
}

const QUARANTINE_COLS: &str = "id, operation_id, original_path, quarantine_path, file_size, \
     file_hash, original_file_id, status, quarantined_at, expires_at, restored_at";

#[allow(clippy::too_many_arguments)]
pub fn insert_quarantine_item(
    conn: &Connection,
    id: &str,
    operation_id: &str,
    original_path: &str,
    // 隔离区路径；系统回收站模式（status="trashed"）传 None。
    quarantine_path: Option<&str>,
    file_size: i64,
    file_hash: Option<&str>,
    original_file_id: Option<&str>,
    status: &str,
    quarantined_at: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO quarantine_items
            (id, operation_id, original_path, quarantine_path, file_size, file_hash,
             original_file_id, status, quarantined_at, expires_at, restored_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL)",
        params![
            id,
            operation_id,
            original_path,
            quarantine_path,
            file_size,
            file_hash,
            original_file_id,
            status,
            quarantined_at
        ],
    )?;
    Ok(())
}

/// 所有行引用过的隔离路径（任意状态；一致性检查用，Sprint 7）。
pub fn referenced_quarantine_paths(
    conn: &Connection,
) -> Result<Vec<String>, DbError> {
    let mut stmt =
        conn.prepare("SELECT quarantine_path FROM quarantine_items WHERE quarantine_path IS NOT NULL")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<String>, rusqlite::Error>>()?)
}

/// 状态仍为 running 的操作（崩溃残留；一致性检查用）。
pub fn running_operations(conn: &Connection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare("SELECT id FROM cleanup_operations WHERE status = 'running'")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<String>, rusqlite::Error>>()?)
}

pub fn get_quarantine_item(conn: &Connection, id: &str) -> Result<Option<QuarantineRow>, DbError> {
    let sql = format!("SELECT {QUARANTINE_COLS} FROM quarantine_items WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map([id], row_to_quarantine)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// 隔离区列表；`status` 为 `None` 时返回全部，按时间倒序。
pub fn fetch_quarantine_items(
    conn: &Connection,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<QuarantineRow>, DbError> {
    let sql = match status {
        Some(_) => format!(
            "SELECT {QUARANTINE_COLS} FROM quarantine_items
             WHERE status = ?1 ORDER BY quarantined_at DESC, rowid DESC LIMIT ?2"
        ),
        None => format!(
            "SELECT {QUARANTINE_COLS} FROM quarantine_items
             ORDER BY quarantined_at DESC, rowid DESC LIMIT ?1"
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = match status {
        Some(s) => stmt.query_map(params![s, limit], row_to_quarantine)?,
        None => stmt.query_map([limit], row_to_quarantine)?,
    };
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn update_quarantine_status(
    conn: &Connection,
    id: &str,
    status: &str,
    restored_at: Option<i64>,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE quarantine_items SET status = ?1, restored_at = ?2 WHERE id = ?3",
        params![status, restored_at, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{migrate, open_in_memory};

    fn seeded(conn: &Connection) -> (String, String) {
        // 一个真实的 scan_task + file_entry + candidate。
        conn.execute(
            "INSERT INTO disks (id, mount_point, filesystem, platform, updated_at)
             VALUES ('d1', '/', 'ext4', 'linux', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scan_tasks (id, disk_id, status, scan_type, created_at)
             VALUES ('t1', 'd1', 'completed', 'full', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_entries
                (id, scan_task_id, path, name, size_bytes, modified_at, device_id, file_id,
                 created_record_at)
             VALUES ('f1', 't1', '/home/u/.cache/a.bin', 'a.bin', 420, 111, 'dev1', 'ino1', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cleanup_candidates
                (id, scan_task_id, file_entry_id, category, risk_level, estimated_bytes,
                 recommendation, status, created_at)
             VALUES ('c1', 't1', 'f1', 'application_cache', 'low', 420,
                     'review_and_clean', 'pending', 1)",
            [],
        )
        .unwrap();
        ("f1".into(), "c1".into())
    }

    #[test]
    fn validation_join_exposes_identity_fields() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seeded(&conn);
        let rows = fetch_candidates_for_validation(&conn, "t1").unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.candidate_id, "c1");
        assert_eq!(r.path, "/home/u/.cache/a.bin");
        assert_eq!(r.entry_size, 420);
        assert_eq!(r.entry_modified_at, Some(111));
        assert_eq!(r.device_id.as_deref(), Some("dev1"));
        assert_eq!(r.file_id.as_deref(), Some("ino1"));
    }

    #[test]
    fn plan_item_operation_lifecycle() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seeded(&conn);

        insert_plan(&conn, "p1", "t1", "confirmed", 420, Some(5), 5).unwrap();
        insert_plan_item(&conn, "pi1", "p1", "c1", "quarantine", "pending").unwrap();
        update_plan_item_status(&conn, "p1", "c1", "quarantined").unwrap();
        update_plan_status(&conn, "p1", "completed", Some(9)).unwrap();
        let plan = get_plan(&conn, "p1").unwrap().unwrap();
        assert_eq!(plan.status, "completed");
        assert_eq!(plan.completed_at, Some(9));

        insert_operation(&conn, "o1", "p1", "quarantine", 420, 6).unwrap();
        finish_operation(&conn, "o1", "completed", 420, None, 8).unwrap();
        let ops = list_operations(&conn, 10).unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].status, "completed");
        assert_eq!(ops[0].actual_bytes, 420);
    }

    #[test]
    fn quarantine_rows_filter_by_status() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seeded(&conn);
        insert_plan(&conn, "p0", "t1", "confirmed", 0, Some(1), 1).unwrap();
        insert_operation(&conn, "o1", "p0", "quarantine", 0, 1).unwrap();

        for (i, st) in ["quarantined", "restored", "purged"].iter().enumerate() {
            insert_quarantine_item(
                &conn,
                &format!("q{i}"),
                "o1",
                &format!("/orig/{i}.bin"),
                Some(&format!("/q/q{i}-{i}.bin")),
                10 + i as i64,
                Some("abcd"),
                Some("ino1"),
                st,
                100 + i as i64,
            )
            .unwrap();
        }
        // 系统回收站模式：quarantine_path = NULL，status = trashed。
        insert_quarantine_item(
            &conn, "qtr", "o1", "/orig/trash.bin", None, 7, Some("ff"), Some("ino9"),
            "trashed", 130,
        )
        .unwrap();
        let trashed = get_quarantine_item(&conn, "qtr").unwrap().unwrap();
        assert_eq!(trashed.status, "trashed");
        assert_eq!(trashed.quarantine_path, None);

        assert_eq!(fetch_quarantine_items(&conn, None, 50).unwrap().len(), 4);
        let q = fetch_quarantine_items(&conn, Some("quarantined"), 50).unwrap();
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].id, "q0");
        // 倒序：最新隔离在前（qtr quarantined_at=130 最大）。
        assert_eq!(fetch_quarantine_items(&conn, None, 50).unwrap()[0].id, "qtr");

        update_quarantine_status(&conn, "q0", "restored", Some(200)).unwrap();
        let got = get_quarantine_item(&conn, "q0").unwrap().unwrap();
        assert_eq!(got.status, "restored");
        assert_eq!(got.restored_at, Some(200));
        assert!(get_quarantine_item(&conn, "ghost").unwrap().is_none());
    }

    #[test]
    fn quarantine_requires_existing_operation() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let err = insert_quarantine_item(
            &conn,
            "q1",
            "missing-op",
            "/a",
            Some("/q/a"),
            1,
            None,
            None,
            "quarantined",
            1,
        );
        assert!(err.is_err(), "FK 应拦住无操作记录的隔离项");
    }

    #[test]
    fn candidate_status_updates() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seeded(&conn);
        assert_eq!(update_candidate_status(&conn, "c1", "quarantined"), 1);
        assert_eq!(update_candidate_status(&conn, "ghost", "pending"), 0);
        let s: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE id='c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s, "quarantined");
    }
}
