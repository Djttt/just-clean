//! Agent 工具注册表（Claude.md §4.3）：只读查询 + create_cleanup_plan。
//! 刻意没有 delete_file —— AI 只能生成计划，执行走本地确认（§3）。

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use database::{analysis_store, cleanup_store};

/// 工具定义（JSON-schema 子集，随请求发给 LLM）。
pub struct AgentTool {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

/// §4.3 工具集（scan_directory 为 MVP 只读摘要版）。
pub fn tool_defs() -> Vec<AgentTool> {
    let empty = json!({"type": "object", "properties": {}});
    vec![
        AgentTool {
            name: "get_disk_overview",
            description: "磁盘分区与容量概览",
            input_schema: empty.clone(),
        },
        AgentTool {
            name: "scan_directory",
            description: "当前扫描任务摘要（MVP：不触发新扫描）",
            input_schema: empty.clone(),
        },
        AgentTool {
            name: "get_large_files",
            description: "大文件列表",
            input_schema: json!({"type": "object", "properties": {
                "limit": {"type": "integer"},
                "min_size": {"type": "integer", "description": "字节"}
            }}),
        },
        AgentTool {
            name: "get_duplicate_groups",
            description: "重复文件组（按浪费空间降序）",
            input_schema: json!({"type": "object", "properties": {
                "limit": {"type": "integer"}
            }}),
        },
        AgentTool {
            name: "get_cache_candidates",
            description: "缓存类清理候选",
            input_schema: empty.clone(),
        },
        AgentTool {
            name: "analyze_file_metadata",
            description: "按 file_entry id 取文件元数据",
            input_schema: json!({"type": "object", "properties": {
                "file_ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["file_ids"]}),
        },
        AgentTool {
            name: "get_cleanup_candidates",
            description: "全部清理候选",
            input_schema: empty.clone(),
        },
        AgentTool {
            name: "create_cleanup_plan",
            description: "按候选 id 生成清理计划（只建计划，不执行）",
            input_schema: json!({"type": "object", "properties": {
                "candidate_ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["candidate_ids"]}),
        },
    ]
}

pub fn is_registered(name: &str) -> bool {
    tool_defs().iter().any(|t| t.name == name)
}

/// 工具执行上下文：绑定数据库与当前扫描任务。
pub struct AgentCtx<'a> {
    pub conn: &'a Connection,
    pub task_id: &'a str,
    pub now_ms: i64,
}

/// 执行一个工具调用；未知工具报错（绝不落到删除路径）。
pub fn dispatch_tool(ctx: &AgentCtx, name: &str, args: &Value) -> Result<Value, String> {
    let limit = || args.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
    match name {
        "get_disk_overview" => {
            let disks: Vec<Value> = storage::get_disk_infos()
                .into_iter()
                .map(|d| {
                    json!({
                        "mount": d.mount_point,
                        "filesystem": d.filesystem,
                        "total_bytes": d.total_bytes,
                        "used_bytes": d.used_bytes,
                        "available_bytes": d.available_bytes,
                    })
                })
                .collect();
            Ok(json!({ "disks": disks }))
        }
        "scan_directory" => {
            let files = database::scan_store::count_file_entries(ctx.conn, ctx.task_id)
                .map_err(|e| e.to_string())?;
            Ok(json!({ "task_id": ctx.task_id, "files_indexed": files }))
        }
        "get_large_files" => {
            let min = args.get("min_size").and_then(|v| v.as_i64()).unwrap_or(0);
            let rows = analysis_store::query_files(
                ctx.conn,
                ctx.task_id,
                min,
                None,
                analysis_store::SortBy::SizeDesc,
                limit(),
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({ "files": rows.iter().map(file_json).collect::<Vec<_>>() }))
        }
        "get_duplicate_groups" => {
            let groups =
                analysis_store::fetch_duplicate_groups(ctx.conn, ctx.task_id, limit())
                    .map_err(|e| e.to_string())?;
            let out: Vec<Value> = groups
                .iter()
                .map(|g| {
                    json!({
                        "file_size": g.file_size,
                        "member_count": g.member_count,
                        "wasted_bytes": g.total_wasted_bytes,
                        "paths": g.members.iter().map(|m| m.path.clone()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(json!({ "groups": out }))
        }
        "get_cache_candidates" => candidates_json(ctx, Some("application_cache")),
        "get_cleanup_candidates" => candidates_json(ctx, None),
        "analyze_file_metadata" => {
            let ids: Vec<String> = args
                .get("file_ids")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if ids.is_empty() {
                return Err("analyze_file_metadata 需要 file_ids".into());
            }
            let mut out = Vec::new();
            for id in &ids {
                let row: Option<(String, String, i64)> = ctx
                    .conn
                    .query_row(
                        "SELECT path, name, size_bytes FROM file_entries WHERE id = ?1",
                        params![id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .ok();
                match row {
                    Some((path, name, size)) => out.push(json!({
                        "id": id, "name": name, "path": path, "size_bytes": size
                    })),
                    None => out.push(json!({ "id": id, "error": "not found" })),
                }
            }
            Ok(json!({ "files": out }))
        }
        "create_cleanup_plan" => create_cleanup_plan(ctx, args),
        other => Err(format!("未注册的工具: {other}（AI 不能直接删除文件）")),
    }
}

fn file_json(f: &analysis_store::FileRow) -> Value {
    json!({ "id": f.id, "name": f.name, "path": f.path, "size_bytes": f.size_bytes })
}

fn candidates_json(ctx: &AgentCtx, category: Option<&str>) -> Result<Value, String> {
    let rows = analysis_store::fetch_candidates(ctx.conn, ctx.task_id, category, 50)
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "candidates": rows.iter().map(|c| json!({
            "id": c.id,
            "name": c.name,
            "path": c.path,
            "category": c.category,
            "risk_level": c.risk_level,
            "estimated_bytes": c.estimated_bytes,
        })).collect::<Vec<_>>()
    }))
}

/// 只建计划（cleanup_plans/items），不产生 cleanup_operations —— 等用户确认执行。
fn create_cleanup_plan(ctx: &AgentCtx, args: &Value) -> Result<Value, String> {
    let ids: Vec<String> = args
        .get("candidate_ids")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return Err("create_cleanup_plan 需要 candidate_ids".into());
    }
    let pv = cleaner::preview(ctx.conn, ctx.task_id, &ids).map_err(|e| e.to_string())?;
    let plan_id = uuid::Uuid::new_v4().to_string();
    cleanup_store::insert_plan(
        ctx.conn,
        &plan_id,
        ctx.task_id,
        "proposed",
        pv.estimated_bytes,
        None,
        ctx.now_ms,
    )
    .map_err(|e| e.to_string())?;
    for item in pv.items.iter().filter(|i| i.include) {
        cleanup_store::insert_plan_item(
            ctx.conn,
            &uuid::Uuid::new_v4().to_string(),
            &plan_id,
            &item.candidate_id,
            "quarantine",
            "pending",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(json!({
        "plan_id": plan_id,
        "included": pv.included_count,
        "rejected": pv.rejected_count,
        "estimated_bytes": pv.estimated_bytes,
        "note": "计划已生成，等待用户在界面确认后执行",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> (Connection, String) {
        let conn = database::open_in_memory().unwrap();
        database::migrate(&conn).unwrap();
        let task = format!("t-{name}");
        conn.execute(
            "INSERT INTO scan_tasks (id, status, scan_type, created_at) VALUES (?1, 'completed', 'manual', 1)",
            params![task],
        )
        .unwrap();
        (conn, task)
    }

    fn seed_file(conn: &Connection, task: &str, id: &str, path: &str, size: i64) {
        conn.execute(
            "INSERT INTO file_entries (id, scan_task_id, path, name, file_type, size_bytes, is_directory, created_record_at)
             VALUES (?1, ?2, ?3, ?4, 'file', ?5, 0, 1)",
            params![
                id,
                task,
                path,
                // Windows 路径是 `\` 分隔：rsplit('/') 会整串漏过来。
                std::path::Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string()),
                size
            ],
        )
        .unwrap();
    }

    fn seed_candidate(conn: &Connection, task: &str, id: &str, file_id: &str, category: &str, bytes: i64) {
        conn.execute(
            "INSERT INTO cleanup_candidates (id, scan_task_id, file_entry_id, category, risk_level, estimated_bytes, recommendation, created_at)
             VALUES (?1, ?2, ?3, ?4, 'low', ?5, 'review_and_clean', 1)",
            params![id, task, file_id, category, bytes],
        )
        .unwrap();
    }

    #[test]
    fn registry_has_readonly_tools_and_never_delete() {
        let names: Vec<&str> = tool_defs().iter().map(|t| t.name).collect();
        for expected in [
            "get_disk_overview",
            "get_large_files",
            "get_duplicate_groups",
            "get_cache_candidates",
            "analyze_file_metadata",
            "get_cleanup_candidates",
            "create_cleanup_plan",
        ] {
            assert!(names.contains(&expected), "缺工具 {expected}");
        }
        assert!(!is_registered("delete_file"));
    }

    #[test]
    fn dispatch_queries_and_plan() {
        let (conn, task) = base("dispatch");
        // preview 有真实身份校验（文件必须存在且大小一致）→ 落盘临时文件。
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ai-dispatch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app/.cache")).unwrap();
        let big = dir.join("big.bin");
        let blob = dir.join("app/.cache/blob");
        std::fs::write(&big, vec![b'A'; 100]).unwrap();
        std::fs::write(&blob, vec![b'B'; 50]).unwrap();
        let big_s = big.to_string_lossy().into_owned();
        let blob_s = blob.to_string_lossy().into_owned();

        seed_file(&conn, &task, "f1", &big_s, 100);
        seed_file(&conn, &task, "f2", &blob_s, 50);
        seed_candidate(&conn, &task, "c1", "f2", "application_cache", 50);

        let ctx = AgentCtx { conn: &conn, task_id: &task, now_ms: 42 };

        let large = dispatch_tool(&ctx, "get_large_files", &json!({"limit": 5})).unwrap();
        assert_eq!(large["files"][0]["name"], "big.bin");

        let cache = dispatch_tool(&ctx, "get_cache_candidates", &json!({})).unwrap();
        assert_eq!(cache["candidates"][0]["id"], "c1");

        let meta =
            dispatch_tool(&ctx, "analyze_file_metadata", &json!({"file_ids": ["f1", "zz"]}))
                .unwrap();
        assert_eq!(meta["files"][0]["size_bytes"], 100);
        assert!(meta["files"][1]["error"].is_string());

        // create_cleanup_plan：计划行落下，操作表纹丝不动。
        let plan = dispatch_tool(&ctx, "create_cleanup_plan", &json!({"candidate_ids": ["c1"]}))
            .unwrap();
        assert_eq!(plan["included"], 1);
        let plan_id = plan["plan_id"].as_str().unwrap().to_string();
        let (status, est): (String, i64) = conn
            .query_row(
                "SELECT status, estimated_bytes FROM cleanup_plans WHERE id=?1",
                params![plan_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "proposed");
        assert_eq!(est, 50);
        let items: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM cleanup_plan_items WHERE plan_id=?1 AND status='pending'",
                params![plan_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(items, 1);
        let ops: i64 = conn
            .query_row("SELECT COUNT(*) FROM cleanup_operations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ops, 0, "AI 建计划不产生执行记录");

        assert!(dispatch_tool(&ctx, "delete_file", &json!({})).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
