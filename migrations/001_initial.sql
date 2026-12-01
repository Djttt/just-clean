-- SpacePilot AI — initial schema (Claude.md §5.3)
-- Applied by the `database` crate; tracked via PRAGMA user_version.

-- 1. 磁盘
CREATE TABLE IF NOT EXISTS disks (
    id TEXT PRIMARY KEY,
    mount_point TEXT NOT NULL,
    volume_name TEXT,
    filesystem TEXT,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    available_bytes INTEGER NOT NULL DEFAULT 0,
    used_bytes INTEGER NOT NULL DEFAULT 0,
    platform TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 2. 扫描任务
CREATE TABLE IF NOT EXISTS scan_tasks (
    id TEXT PRIMARY KEY,
    disk_id TEXT,
    status TEXT NOT NULL,
    scan_type TEXT NOT NULL,
    files_scanned INTEGER DEFAULT 0,
    bytes_scanned INTEGER DEFAULT 0,
    errors_count INTEGER DEFAULT 0,
    started_at INTEGER,
    completed_at INTEGER,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (disk_id) REFERENCES disks(id)
);

-- 3. 授权扫描目录
CREATE TABLE IF NOT EXISTS scan_roots (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    root_path TEXT NOT NULL,
    permission_status TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id) REFERENCES scan_tasks(id)
);

-- 4. 文件元数据
CREATE TABLE IF NOT EXISTS file_entries (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    disk_id TEXT,
    parent_id TEXT,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    extension TEXT,
    mime_type TEXT,
    file_type TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER,
    modified_at INTEGER,
    accessed_at INTEGER,
    file_id TEXT,
    device_id TEXT,
    is_directory INTEGER NOT NULL DEFAULT 0,
    is_symlink INTEGER NOT NULL DEFAULT 0,
    is_hidden INTEGER NOT NULL DEFAULT 0,
    scan_status TEXT NOT NULL DEFAULT 'indexed',
    created_record_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id) REFERENCES scan_tasks(id)
);

CREATE INDEX IF NOT EXISTS idx_files_scan ON file_entries(scan_task_id);
CREATE INDEX IF NOT EXISTS idx_files_size ON file_entries(size_bytes DESC);
CREATE INDEX IF NOT EXISTS idx_files_type ON file_entries(file_type);
CREATE INDEX IF NOT EXISTS idx_files_path ON file_entries(path);

-- 5. 文件哈希
CREATE TABLE IF NOT EXISTS file_hashes (
    id TEXT PRIMARY KEY,
    file_entry_id TEXT NOT NULL,
    algorithm TEXT NOT NULL,
    hash_value TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    modified_at INTEGER,
    computed_at INTEGER NOT NULL,
    FOREIGN KEY (file_entry_id) REFERENCES file_entries(id),
    UNIQUE(file_entry_id, algorithm)
);

CREATE INDEX IF NOT EXISTS idx_hash_value ON file_hashes(algorithm, hash_value);

-- 6. 重复文件组
CREATE TABLE IF NOT EXISTS duplicate_groups (
    id TEXT PRIMARY KEY,
    algorithm TEXT NOT NULL,
    hash_value TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    member_count INTEGER NOT NULL,
    total_wasted_bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS duplicate_members (
    id TEXT PRIMARY KEY,
    group_id TEXT NOT NULL,
    file_entry_id TEXT NOT NULL,
    keep_recommended INTEGER DEFAULT 0,
    FOREIGN KEY (group_id) REFERENCES duplicate_groups(id),
    FOREIGN KEY (file_entry_id) REFERENCES file_entries(id)
);

-- 7. 清理规则
CREATE TABLE IF NOT EXISTS cleanup_rules (
    id TEXT PRIMARY KEY,
    rule_name TEXT NOT NULL,
    category TEXT NOT NULL,
    platform TEXT NOT NULL,
    rule_version INTEGER NOT NULL,
    risk_level TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    rule_config_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 8. 清理候选
CREATE TABLE IF NOT EXISTS cleanup_candidates (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    file_entry_id TEXT,
    rule_id TEXT,
    category TEXT NOT NULL,
    risk_level TEXT NOT NULL,
    estimated_bytes INTEGER NOT NULL DEFAULT 0,
    recommendation TEXT NOT NULL,
    reason TEXT,
    ai_analysis_id TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id) REFERENCES scan_tasks(id),
    FOREIGN KEY (file_entry_id) REFERENCES file_entries(id),
    FOREIGN KEY (rule_id) REFERENCES cleanup_rules(id)
);

-- 9. 清理计划
CREATE TABLE IF NOT EXISTS cleanup_plans (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    status TEXT NOT NULL,
    estimated_bytes INTEGER NOT NULL,
    confirmation_token_hash TEXT,
    created_at INTEGER NOT NULL,
    confirmed_at INTEGER,
    completed_at INTEGER,
    FOREIGN KEY (scan_task_id) REFERENCES scan_tasks(id)
);

CREATE TABLE IF NOT EXISTS cleanup_plan_items (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL,
    candidate_id TEXT NOT NULL,
    action_type TEXT NOT NULL,
    status TEXT NOT NULL,
    FOREIGN KEY (plan_id) REFERENCES cleanup_plans(id),
    FOREIGN KEY (candidate_id) REFERENCES cleanup_candidates(id)
);

-- 10. 清理操作
CREATE TABLE IF NOT EXISTS cleanup_operations (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL,
    status TEXT NOT NULL,
    operation_type TEXT NOT NULL,
    requested_bytes INTEGER NOT NULL DEFAULT 0,
    actual_bytes INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    started_at INTEGER,
    completed_at INTEGER,
    FOREIGN KEY (plan_id) REFERENCES cleanup_plans(id)
);

-- 11. 隔离区
CREATE TABLE IF NOT EXISTS quarantine_items (
    id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL,
    original_path TEXT NOT NULL,
    quarantine_path TEXT,
    file_size INTEGER NOT NULL,
    file_hash TEXT,
    original_file_id TEXT,
    status TEXT NOT NULL,
    quarantined_at INTEGER NOT NULL,
    expires_at INTEGER,
    restored_at INTEGER,
    FOREIGN KEY (operation_id) REFERENCES cleanup_operations(id)
);

-- 12. AI 分析
CREATE TABLE IF NOT EXISTS ai_analyses (
    id TEXT PRIMARY KEY,
    target_type TEXT NOT NULL,
    target_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    model_name TEXT,
    category TEXT,
    risk_level TEXT,
    recommendation TEXT,
    explanation TEXT,
    confidence REAL,
    input_metadata_json TEXT,
    result_json TEXT,
    created_at INTEGER NOT NULL
);

-- 13. 软件设置
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
