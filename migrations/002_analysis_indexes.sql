-- Sprint 2 文件分析：查询热点索引（Claude.md §3.5 哈希复用、§7.3）。
-- 只加索引，不动表结构，旧库升级零风险。

-- 大文件 / 去重预筛选：按 (scan_task_id, size_bytes) 过滤与聚合。
CREATE INDEX IF NOT EXISTS idx_files_scan_size
ON file_entries(scan_task_id, size_bytes);

-- 哈希复用（增量）：按文件身份 (device_id, file_id) 找上一轮扫描的哈希。
CREATE INDEX IF NOT EXISTS idx_files_identity
ON file_entries(device_id, file_id, size_bytes);

-- 分类统计：按扫描任务分组 file_type。
CREATE INDEX IF NOT EXISTS idx_files_scan_type
ON file_entries(scan_task_id, file_type);

-- 组成员回查。
CREATE INDEX IF NOT EXISTS idx_dupmembers_group
ON duplicate_members(group_id);

-- 候选查询。
CREATE INDEX IF NOT EXISTS idx_candidates_scan
ON cleanup_candidates(scan_task_id);
