import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/cleanup_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../data/settings_api.dart';
import '../../src/rust/api.dart' as frb;

/// 清理流程 UI 状态（清理中心 / 重复文件页共用）。
class CleanupUiState {
  const CleanupUiState({
    this.busy = false,
    this.error,
    this.selection = const {},
    this.lastExecution,
  });

  final bool busy;
  final String? error;

  /// 勾选的候选 id。
  final Set<String> selection;
  final frb.ApiCleanupExecution? lastExecution;

  CleanupUiState copyWith({
    bool? busy,
    String? error,
    bool clearError = false,
    Set<String>? selection,
    frb.ApiCleanupExecution? lastExecution,
  }) => CleanupUiState(
    busy: busy ?? this.busy,
    error: clearError ? null : (error ?? this.error),
    selection: selection ?? this.selection,
    lastExecution: lastExecution ?? this.lastExecution,
  );
}

/// 清理控制器：勾选 → 预览 → 用户确认（widget 层弹窗）→ 执行（移入隔离区）。
class CleanupController extends Notifier<CleanupUiState> {
  CleanupRepository get _repo => ref.read(cleanupRepositoryProvider);
  String get _db => defaultDbPath();

  /// 读取设置（await 懒 FutureProvider：直接 `.value` 在没人看设置页时为
  /// null，会把用户配置的隔离区目录/清理方式静默忽略）。
  Future<(String dir, String mode)> _loadPrefs() async {
    Map<String, String> map = const {};
    try {
      map = await ref.read(settingsMapProvider.future);
    } catch (_) {
      // 读失败用默认值。
    }
    final dir = map[SettingKeys.quarantineDir];
    final mode = map[SettingKeys.cleanupMode];
    return (
      (dir == null || dir.isEmpty) ? defaultQuarantineDir() : dir,
      (mode == null || mode.isEmpty) ? 'quarantine' : mode,
    );
  }

  @override
  CleanupUiState build() => const CleanupUiState();

  void toggle(String candidateId) {
    final next = {...state.selection};
    next.contains(candidateId) ? next.remove(candidateId) : next.add(candidateId);
    state = state.copyWith(selection: next);
  }

  void selectAll(Iterable<String> ids) =>
      state = state.copyWith(selection: {...ids});

  void clearSelection() => state = state.copyWith(selection: const {});

  /// 收起完成视图。
  void resetDone() => state = CleanupUiState(selection: state.selection);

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
      final (dir, mode) = await _loadPrefs();
      final ex = await _repo.executeCleanup(
        dbPath: _db,
        taskId: taskId,
        candidateIds: candidateIds,
        quarantineDir: dir,
        confirm: true,
        mode: mode,
      );
      state = state.copyWith(
        busy: false,
        lastExecution: ex,
        selection: const {},
      );
      return true;
    } catch (e) {
      state = state.copyWith(busy: false, error: '清理失败：$e');
      return false;
    }
  }
}

final cleanupControllerProvider =
    NotifierProvider<CleanupController, CleanupUiState>(CleanupController.new);
