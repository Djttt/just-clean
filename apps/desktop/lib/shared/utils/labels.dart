/// 与 Rust wire 值对齐的中文标签（Sprint 4 起各页共用）。
library;

/// 文件/候选类别标签（对齐 scanner::classifier 与 rules 的 category）。
String categoryLabel(String wire) => switch (wire) {
  'application_cache' => '应用缓存',
  'temp_file' => '临时文件',
  'installer' => '安装包',
  'dev_dependency' => '开发依赖',
  'dev_environment' => '开发环境',
  'duplicate_file' => '重复文件',
  'large_file' => '大文件',
  'document' => '文档',
  'image' => '图片',
  'video' => '视频',
  'audio' => '音频',
  'archive' => '压缩包',
  'executable' => '程序',
  'other' => '其他',
  'file' => '其他文件',
  'directory' => '目录',
  _ => wire,
};

/// 风险等级标签（对齐 rules::RiskLevel）。
String riskLabel(String wire) => switch (wire) {
  'safe' => '安全',
  'low' => '低风险',
  'medium' => '中风险',
  'high' => '高风险',
  'blocked' => '禁止',
  _ => wire,
};

/// 隔离区条目状态标签。
String quarantineStatusLabel(String wire) => switch (wire) {
  'quarantined' => '隔离中',
  'restored' => '已恢复',
  'purged' => '已删除',
  'trashed' => '系统回收站',
  _ => wire,
};

/// 清理中心类别过滤 chips（label → category wire，null = 全部）。
const List<(String, String?)> categoryFilters = [
  ('全部', null),
  ('应用缓存', 'application_cache'),
  ('临时文件', 'temp_file'),
  ('安装包', 'installer'),
  ('开发依赖', 'dev_dependency'),
  ('重复文件', 'duplicate_file'),
  ('大文件', 'large_file'),
];

/// 清理操作日志状态标签。
String operationStatusLabel(String wire) => switch (wire) {
  'completed' => '完成',
  'partial' => '部分完成',
  'failed' => '失败',
  'pending' => '进行中',
  _ => wire,
};

/// 大文件排序下拉选项（label → SortBy wire）。
const List<(String, String)> largeFileSorts = [
  ('按大小 ↓', 'size_desc'),
  ('按大小 ↑', 'size_asc'),
  ('最近修改', 'modified_desc'),
  ('最早修改', 'modified_asc'),
  ('名称 A→Z', 'name_asc'),
];
