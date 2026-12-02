import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;

/// 文件分析门面（Sprint 2）；widget 测试注入 fake，真实实现走 frb。
abstract class AnalysisRepository {
  /// 对已完成的扫描任务跑分析（哈希去重 + 重复组 + 清理候选）。
  Future<frb.ApiAnalysisSummary> runAnalysis({
    required String dbPath,
    required String taskId,
  });

  /// 大文件列表（默认 Top 100，按大小降序）。
  Future<List<frb.ApiFileRow>> getLargeFiles({
    required String dbPath,
    required String taskId,
    int minSizeBytes,
    int limit,
    String sortBy,
  });

  /// 按类型分类统计。
  Future<List<frb.ApiCategoryStat>> getCategoryStats({
    required String dbPath,
    required String taskId,
  });

  /// 重复组列表（按浪费空间降序）。
  Future<List<frb.ApiDuplicateGroup>> getDuplicateGroups({
    required String dbPath,
    required String taskId,
    int limit,
  });

  /// 清理候选列表。
  Future<List<frb.ApiCleanupCandidate>> getCandidates({
    required String dbPath,
    required String taskId,
    String? category,
    int limit,
  });
}

/// 真实实现 — flutter_rust_bridge 生成的异步函数（Rust 线程池执行，不卡 UI）。
class FrbAnalysisRepository implements AnalysisRepository {
  const FrbAnalysisRepository();

  @override
  Future<frb.ApiAnalysisSummary> runAnalysis({
    required String dbPath,
    required String taskId,
  }) => frb.runAnalysis(dbPath: dbPath, taskId: taskId);

  @override
  Future<List<frb.ApiFileRow>> getLargeFiles({
    required String dbPath,
    required String taskId,
    int minSizeBytes = 0,
    int limit = 100,
    String sortBy = 'size_desc',
  }) => frb.getLargeFiles(
    dbPath: dbPath,
    taskId: taskId,
    minSizeBytes: minSizeBytes,
    limit: limit,
    sortBy: sortBy,
  );

  @override
  Future<List<frb.ApiCategoryStat>> getCategoryStats({
    required String dbPath,
    required String taskId,
  }) => frb.getCategoryStats(dbPath: dbPath, taskId: taskId);

  @override
  Future<List<frb.ApiDuplicateGroup>> getDuplicateGroups({
    required String dbPath,
    required String taskId,
    int limit = 50,
  }) => frb.getDuplicateGroups(dbPath: dbPath, taskId: taskId, limit: limit);

  @override
  Future<List<frb.ApiCleanupCandidate>> getCandidates({
    required String dbPath,
    required String taskId,
    String? category,
    int limit = 200,
  }) => frb.getCleanupCandidates(
    dbPath: dbPath,
    taskId: taskId,
    category: category,
    limit: limit,
  );
}

final analysisRepositoryProvider = Provider<AnalysisRepository>(
  (ref) => const FrbAnalysisRepository(),
);
