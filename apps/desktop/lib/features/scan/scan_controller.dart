import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/scan_api.dart';
import '../../src/rust/api.dart' as frb;
import '../session/session_controller.dart';

/// 扫描页 UI 状态。
class ScanUiState {
  const ScanUiState({
    this.taskId,
    this.snapshot,
    this.error,
    this.starting = false,
  });

  final String? taskId;
  final frb.ApiScanSnapshot? snapshot;
  final String? error;
  final bool starting;

  ScanStatus get status => starting
      ? ScanStatus.queued
      : ScanStatus.parse(snapshot?.status ?? 'idle');

  bool get active =>
      starting ||
      (snapshot != null && !ScanStatus.parse(snapshot!.status).isTerminal);

  ScanUiState copyWith({
    String? taskId,
    frb.ApiScanSnapshot? snapshot,
    String? error,
    bool? starting,
    bool clearError = false,
  }) => ScanUiState(
    taskId: taskId ?? this.taskId,
    snapshot: snapshot ?? this.snapshot,
    error: clearError ? null : (error ?? this.error),
    starting: starting ?? this.starting,
  );
}

/// 扫描任务控制器：启动后每 200ms 轮询快照，直到终态（Claude.md §3.3 事件聚合建议）。
class ScanController extends Notifier<ScanUiState> {
  Timer? _poll;

  ScanRepository get _repo => ref.read(scanRepositoryProvider);

  static const pollInterval = Duration(milliseconds: 200);

  @override
  ScanUiState build() {
    ref.onDispose(() => _poll?.cancel());
    return const ScanUiState();
  }

  Future<void> startScan(String rootPath, {String? dbPath}) async {
    _poll?.cancel();
    state = ScanUiState(starting: true);
    try {
      final id = await _repo.startScan(
        dbPath: dbPath ?? defaultDbPath(),
        roots: [rootPath],
      );
      state = ScanUiState(taskId: id);
      await _pollOnce();
      _poll = Timer.periodic(pollInterval, (_) => _pollOnce());
    } catch (e) {
      state = ScanUiState(error: '启动扫描失败：$e');
    }
  }

  Future<void> pause() => _control((id) => _repo.pauseScan(id));

  Future<void> resume() => _control((id) => _repo.resumeScan(id));

  Future<void> cancel() => _control((id) => _repo.cancelScan(id));

  Future<void> _control(Future<void> Function(String id) op) async {
    final id = state.taskId;
    if (id == null) return;
    try {
      await op(id);
      await _pollOnce();
    } catch (e) {
      state = state.copyWith(error: e.toString());
    }
  }

  Future<void> _pollOnce() async {
    final id = state.taskId;
    if (id == null) return;
    try {
      final snap = await _repo.getSnapshot(id);
      if (snap == null) return;
      state = state.copyWith(snapshot: snap);
      if (ScanStatus.parse(snap.status).isTerminal) {
        _poll?.cancel();
        _poll = null;
        // 让首页「上次扫描」立刻可见。
        ref.invalidate(latestTaskProvider);
      }
    } catch (e) {
      _poll?.cancel();
      _poll = null;
      state = state.copyWith(error: '轮询失败：$e');
    }
  }
}

final scanControllerProvider = NotifierProvider<ScanController, ScanUiState>(
  ScanController.new,
);
