import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/analysis_api.dart';
import '../../data/scan_api.dart';
import '../../src/rust/api.dart' as frb;

/// 当前分析会话：扫描完成后进入结果/大文件/重复/清理页共用同一个任务。
class ScanSession {
  const ScanSession({
    this.taskId,
    this.summary,
    this.analyzing = false,
    this.error,
  });

  final String? taskId;
  final frb.ApiAnalysisSummary? summary;
  final bool analyzing;
  final String? error;

  bool get hasAnalysis => summary != null;
}

/// 最近一次 completed 扫描（冷启动恢复「上次扫描」，Sprint 4）。
final latestTaskProvider = FutureProvider<frb.ApiTaskSummary?>(
  (ref) =>
      ref.watch(scanRepositoryProvider).getLatestScanTask(dbPath: defaultDbPath()),
);

/// 会话控制器：扫描完成 → 记任务 → 跑分析 → 结果页取数。
class SessionController extends Notifier<ScanSession> {
  @override
  ScanSession build() => const ScanSession();

  /// 运行文件分析；成功返回 true（summary 已就绪）。
  Future<bool> startAnalysis(String taskId) async {
    state = ScanSession(taskId: taskId, analyzing: true);
    try {
      final s = await ref
          .read(analysisRepositoryProvider)
          .runAnalysis(dbPath: defaultDbPath(), taskId: taskId);
      state = ScanSession(taskId: taskId, summary: s);
      return true;
    } catch (e) {
      state = ScanSession(taskId: taskId, error: '分析失败：$e');
      return false;
    }
  }

  /// 直接切换当前任务（例如从首页进入「上次扫描」的结果）。
  void setTask(String taskId) {
    if (state.taskId != taskId) {
      state = ScanSession(taskId: taskId);
    }
  }

  void clearError() {
    if (state.error != null) {
      state = ScanSession(taskId: state.taskId, summary: state.summary);
    }
  }
}

final sessionControllerProvider =
    NotifierProvider<SessionController, ScanSession>(SessionController.new);

/// 当前生效任务 id：活动会话优先，其次最近一次 completed 扫描。
final currentTaskIdProvider = Provider<String?>((ref) {
  final session = ref.watch(sessionControllerProvider);
  if (session.taskId != null) return session.taskId;
  return ref.watch(latestTaskProvider).value?.taskId;
});
