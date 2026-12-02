import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/analysis_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../src/rust/api.dart' as frb;

/// 分析页 UI 状态：一次 run 的汇总 + 四个查询视图的结果。
class AnalysisUiState {
  const AnalysisUiState({
    this.running = false,
    this.error,
    this.summary,
    this.largeFiles = const [],
    this.categories = const [],
    this.duplicates = const [],
    this.candidates = const [],
  });

  final bool running;
  final String? error;
  final frb.ApiAnalysisSummary? summary;
  final List<frb.ApiFileRow> largeFiles;
  final List<frb.ApiCategoryStat> categories;
  final List<frb.ApiDuplicateGroup> duplicates;
  final List<frb.ApiCleanupCandidate> candidates;

  bool get hasResult => summary != null;

  AnalysisUiState copyWith({
    bool? running,
    String? error,
    bool clearError = false,
  }) => AnalysisUiState(
    running: running ?? this.running,
    error: clearError ? null : (error ?? this.error),
    summary: summary,
    largeFiles: largeFiles,
    categories: categories,
    duplicates: duplicates,
    candidates: candidates,
  );
}

/// 分析控制器：run 汇总后并行拉取四个视图（Sprint 2 验收的展示层）。
class AnalysisController extends Notifier<AnalysisUiState> {
  AnalysisRepository get _repo => ref.read(analysisRepositoryProvider);

  @override
  AnalysisUiState build() => const AnalysisUiState();

  Future<void> run(String taskId, {String? dbPath}) async {
    state = state.copyWith(running: true, clearError: true);
    try {
      final db = dbPath ?? defaultDbPath();
      final summary = await _repo.runAnalysis(dbPath: db, taskId: taskId);
      final results = await (
        _repo.getLargeFiles(dbPath: db, taskId: taskId, limit: 10),
        _repo.getCategoryStats(dbPath: db, taskId: taskId),
        _repo.getDuplicateGroups(dbPath: db, taskId: taskId),
        _repo.getCandidates(dbPath: db, taskId: taskId),
      ).wait;
      state = AnalysisUiState(
        summary: summary,
        largeFiles: results.$1,
        categories: results.$2,
        duplicates: results.$3,
        candidates: results.$4,
      );
    } catch (e) {
      state = state.copyWith(running: false, error: '分析失败：$e');
    }
  }
}

final analysisRepositoryProvider = Provider<AnalysisRepository>(
  (ref) => const FrbAnalysisRepository(),
);

final analysisControllerProvider =
    NotifierProvider<AnalysisController, AnalysisUiState>(
      AnalysisController.new,
    );
