import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/cleanup_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../src/rust/api.dart' as frb;

/// 清理面板 UI 状态。
class CleanupUiState {
  const CleanupUiState({
    this.busy = false,
    this.error,
    this.selection = const {},
    this.lastExecution,
    this.quarantine = const [],
  });

  final bool busy;
  final String? error;

  /// 勾选的候选 id。
  final Set<String> selection;
  final frb.ApiCleanupExecution? lastExecution;
  final List<frb.ApiQuarantineItem> quarantine;

  CleanupUiState copyWith({
    bool? busy,
    String? error,
    bool clearError = false,
    Set<String>? selection,
    frb.ApiCleanupExecution? lastExecution,
    List<frb.ApiQuarantineItem>? quarantine,
  }) => CleanupUiState(
    busy: busy ?? this.busy,
    error: clearError ? null : (error ?? this.error),
    selection: selection ?? this.selection,
    lastExecution: lastExecution ?? this.lastExecution,
    quarantine: quarantine ?? this.quarantine,
  );
}

/// 清理控制器：预览 → 用户确认（widget 层弹窗）→ 执行 → 隔离区管理。
class CleanupController extends Notifier<CleanupUiState> {
  CleanupRepository get _repo => ref.read(cleanupRepositoryProvider);
  String get _db => defaultDbPath();

  @override
  CleanupUiState build() => const CleanupUiState();

  void toggle(String candidateId) {
    final next = {...state.selection};
    next.contains(candidateId)
        ? next.remove(candidateId)
        : next.add(candidateId);
    state = state.copyWith(selection: next);
  }

  void clearSelection() => state = state.copyWith(selection: const {});

  /// 预览（供确认弹窗展示），失败返回 null 并写 error。
  Future<frb.ApiCleanupPreview?> preview(
    String taskId,
    List<String> candidateIds,
  ) async {
    try {
      return await _repo.previewCleanup(
        dbPath: _db,
        taskId: taskId,
        candidateIds: candidateIds,
      );
    } catch (e) {
      state = state.copyWith(error: '预览失败：$e');
      return null;
    }
  }

  /// 用户确认后执行清理。返回是否成功。
  Future<bool> execute(String taskId, List<String> candidateIds) async {
    state = state.copyWith(busy: true, clearError: true);
    try {
      final ex = await _repo.executeCleanup(
        dbPath: _db,
        taskId: taskId,
        candidateIds: candidateIds,
        quarantineDir: defaultQuarantineDir(),
        confirm: true,
      );
      state = state.copyWith(
        busy: false,
        lastExecution: ex,
        selection: const {},
      );
      await loadQuarantine();
      return true;
    } catch (e) {
      state = state.copyWith(busy: false, error: '清理失败：$e');
      return false;
    }
  }

  Future<void> loadQuarantine() async {
    try {
      final items = await _repo.listQuarantine(dbPath: _db);
      state = state.copyWith(quarantine: items);
    } catch (e) {
      state = state.copyWith(error: '读取隔离区失败：$e');
    }
  }

  Future<void> restore(String itemId) async {
    state = state.copyWith(busy: true, clearError: true);
    try {
      await _repo.restoreQuarantine(dbPath: _db, itemId: itemId);
      state = state.copyWith(busy: false);
      await loadQuarantine();
    } catch (e) {
      state = state.copyWith(busy: false, error: '恢复失败：$e');
    }
  }

  Future<void> purge(String itemId) async {
    state = state.copyWith(busy: true, clearError: true);
    try {
      await _repo.purgeQuarantine(dbPath: _db, itemId: itemId);
      state = state.copyWith(busy: false);
      await loadQuarantine();
    } catch (e) {
      state = state.copyWith(busy: false, error: '删除失败：$e');
    }
  }
}

final cleanupRepositoryProvider = Provider<CleanupRepository>(
  (ref) => const FrbCleanupRepository(),
);

final cleanupControllerProvider =
    NotifierProvider<CleanupController, CleanupUiState>(CleanupController.new);
