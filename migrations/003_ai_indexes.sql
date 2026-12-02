-- 003：Sprint 5 AI 查询索引（只加索引，不动表结构）。
-- ai_analyses 按目标取最近分析（target_type + target_id + 时间）。

CREATE INDEX IF NOT EXISTS idx_ai_analyses_target
    ON ai_analyses (target_type, target_id, created_at DESC);
