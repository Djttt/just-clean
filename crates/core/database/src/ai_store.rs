//! `ai_analyses` 表访问（Claude.md §5.2 表 #13，Sprint 5）。

use rusqlite::{params, Connection};

/// 一行 AI 分析结果。`provider`：local_heuristic | anthropic | openai。
#[derive(Debug, Clone)]
pub struct AiAnalysisRow {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub provider: String,
    pub model_name: Option<String>,
    pub category: Option<String>,
    pub risk_level: Option<String>,
    pub recommendation: Option<String>,
    pub explanation: Option<String>,
    pub confidence: Option<f64>,
    pub input_metadata_json: Option<String>,
    pub result_json: Option<String>,
    pub created_at: i64,
}

/// 写入一条分析结果。
pub fn insert_analysis(conn: &Connection, r: &AiAnalysisRow) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO ai_analyses (
             id, target_type, target_id, provider, model_name,
             category, risk_level, recommendation, explanation, confidence,
             input_metadata_json, result_json, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        params![
            r.id,
            r.target_type,
            r.target_id,
            r.provider,
            r.model_name,
            r.category,
            r.risk_level,
            r.recommendation,
            r.explanation,
            r.confidence,
            r.input_metadata_json,
            r.result_json,
            r.created_at,
        ],
    )?;
    Ok(())
}

fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AiAnalysisRow> {
    Ok(AiAnalysisRow {
        id: r.get(0)?,
        target_type: r.get(1)?,
        target_id: r.get(2)?,
        provider: r.get(3)?,
        model_name: r.get(4)?,
        category: r.get(5)?,
        risk_level: r.get(6)?,
        recommendation: r.get(7)?,
        explanation: r.get(8)?,
        confidence: r.get(9)?,
        input_metadata_json: r.get(10)?,
        result_json: r.get(11)?,
        created_at: r.get(12)?,
    })
}

const COLUMNS: &str = "id, target_type, target_id, provider, model_name, category, \
     risk_level, recommendation, explanation, confidence, input_metadata_json, \
     result_json, created_at";

/// 某目标最近一次分析；没有则 `None`。
pub fn latest_analysis(
    conn: &Connection,
    target_type: &str,
    target_id: &str,
) -> rusqlite::Result<Option<AiAnalysisRow>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM ai_analyses
         WHERE target_type = ?1 AND target_id = ?2
         ORDER BY created_at DESC LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![target_type, target_id], map_row)?;
    rows.next().transpose()
}

/// 最近的分析记录（最近优先）。
pub fn recent_analyses(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<AiAnalysisRow>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM ai_analyses ORDER BY created_at DESC LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![limit], map_row)?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{migrate, open_in_memory};

    fn row(id: &str, target: &str, created: i64) -> AiAnalysisRow {
        AiAnalysisRow {
            id: id.to_string(),
            target_type: "file".into(),
            target_id: target.to_string(),
            provider: "local_heuristic".into(),
            model_name: None,
            category: Some("application_cache".into()),
            risk_level: Some("low".into()),
            recommendation: Some("quarantine".into()),
            explanation: Some("测试解释".into()),
            confidence: Some(0.9),
            input_metadata_json: Some("{}"
                .into()),
            result_json: Some("{}"
                .into()),
            created_at: created,
        }
    }

    #[test]
    fn insert_and_latest_roundtrip() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        assert_eq!(latest_analysis(&conn, "file", "f1").unwrap().map(|r| r.id), None);

        insert_analysis(&conn, &row("a1", "f1", 100)).unwrap();
        insert_analysis(&conn, &row("a2", "f1", 200)).unwrap();
        insert_analysis(&conn, &row("a3", "f2", 300)).unwrap();

        // 同一目标取最近一条。
        let latest = latest_analysis(&conn, "file", "f1").unwrap().unwrap();
        assert_eq!(latest.id, "a2");
        assert_eq!(latest.confidence, Some(0.9));
        assert_eq!(latest.explanation.as_deref(), Some("测试解释"));

        let recent = recent_analyses(&conn, 10).unwrap();
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].id, "a3", "created_at 降序");
        assert_eq!(recent_analyses(&conn, 2).unwrap().len(), 2);
    }
}
