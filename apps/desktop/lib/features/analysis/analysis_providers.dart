import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/analysis_api.dart';
import '../../data/cleanup_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../src/rust/api.dart' as frb;

/// Sprint 4 各页面的只读查询 provider（按任务/条件取数，页面失效即刷新）。

/// 大文件查询条件。
typedef LargeFilesQuery = ({int minBytes, String sortBy, int limit});

/// 分类统计（甜甜圈 / 结果页）。
final categoryStatsProvider =
    FutureProvider.autoDispose.family<List<frb.ApiCategoryStat>, String>(
  (ref, taskId) => ref
      .watch(analysisRepositoryProvider)
      .getCategoryStats(dbPath: defaultDbPath(), taskId: taskId),
);

/// 大文件列表（过滤 + 排序 + 分页）。
final largeFilesProvider =
    FutureProvider.autoDispose
        .family<List<frb.ApiFileRow>, (String, LargeFilesQuery)>(
          (ref, q) => ref
              .watch(analysisRepositoryProvider)
              .getLargeFiles(
                dbPath: defaultDbPath(),
                taskId: q.$1,
                minSizeBytes: q.$2.minBytes,
                sortBy: q.$2.sortBy,
                limit: q.$2.limit,
              ),
        );

/// 重复组列表（按浪费空间降序）。
final duplicateGroupsProvider =
    FutureProvider.autoDispose.family<List<frb.ApiDuplicateGroup>, String>(
  (ref, taskId) => ref
      .watch(analysisRepositoryProvider)
      .getDuplicateGroups(dbPath: defaultDbPath(), taskId: taskId, limit: 100),
);

/// 清理候选（category = null 为全部）。
final candidatesProvider =
    FutureProvider.autoDispose
        .family<List<frb.ApiCleanupCandidate>, (String, String?)>(
          (ref, q) => ref
              .watch(analysisRepositoryProvider)
              .getCandidates(
                dbPath: defaultDbPath(),
                taskId: q.$1,
                category: q.$2,
                limit: 500,
              ),
        );

/// 操作日志（清理中心底部）。
final cleanupOpsProvider = FutureProvider.autoDispose<List<frb.ApiCleanupOperation>>(
  (ref) => ref
      .watch(cleanupRepositoryProvider)
      .listOperations(dbPath: defaultDbPath(), limit: 20),
);

/// 隔离区列表（status = null 为全部；隔离区页）。
final quarantineProvider =
    FutureProvider.autoDispose.family<List<frb.ApiQuarantineItem>, String?>(
  (ref, status) => ref
      .watch(cleanupRepositoryProvider)
      .listQuarantine(dbPath: defaultDbPath(), status: status, limit: 200),
);

/// 清理/恢复/删除后统一刷新受影响的查询（family provider 整体失效）。
void refreshAfterCleanup(WidgetRef ref) {
  ref.invalidate(candidatesProvider);
  ref.invalidate(duplicateGroupsProvider);
  ref.invalidate(categoryStatsProvider);
  ref.invalidate(largeFilesProvider);
  ref.invalidate(cleanupOpsProvider);
  ref.invalidate(quarantineProvider);
}
