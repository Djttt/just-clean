import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;

/// 默认授权扫描目录 = 用户主目录（Sprint 1 验收：扫描用户授权目录）。
String defaultScanRoot() {
  final env = Platform.environment;
  return env['HOME'] ?? env['USERPROFILE'] ?? '.';
}

/// 默认数据库位置：`~/.spacepilot/spacepilot.db`（跨平台，无需插件）。
String defaultDbPath() {
  final sep = Platform.pathSeparator;
  return '${defaultScanRoot()}$sep.spacepilot${sep}spacepilot.db';
}

/// 扫描任务门面；widget 测试注入 fake，真实实现调用 Rust。
abstract class ScanRepository {
  /// 启动后台扫描，返回任务 id。
  Future<String> startScan({
    required String dbPath,
    required List<String> roots,
  });

  /// 轮询快照；任务不存在返回 null。
  Future<frb.ApiScanSnapshot?> getSnapshot(String taskId);

  /// 最近一次 completed 扫描（冷启动恢复会话，Sprint 4）。
  Future<frb.ApiTaskSummary?> getLatestScanTask({required String dbPath});

  /// 目录权限实测（Sprint 6 授权预检）。
  Future<frb.ApiProbeResult> probeDirectory(String path);

  Future<void> pauseScan(String taskId);
  Future<void> resumeScan(String taskId);
  Future<void> cancelScan(String taskId);
}

/// 真实实现 — flutter_rust_bridge 生成的函数。
class FrbScanRepository implements ScanRepository {
  const FrbScanRepository();

  @override
  Future<String> startScan({
    required String dbPath,
    required List<String> roots,
  }) => frb.startScan(dbPath: dbPath, roots: roots, maxDepth: null);

  @override
  Future<frb.ApiScanSnapshot?> getSnapshot(String taskId) =>
      frb.getScanSnapshot(taskId: taskId);

  @override
  Future<frb.ApiTaskSummary?> getLatestScanTask({required String dbPath}) =>
      frb.getLatestScanTask(dbPath: dbPath);

  @override
  Future<frb.ApiProbeResult> probeDirectory(String path) =>
      frb.probeDirectory(path: path);

  @override
  Future<void> pauseScan(String taskId) => frb.pauseScan(taskId: taskId);

  @override
  Future<void> resumeScan(String taskId) => frb.resumeScan(taskId: taskId);

  @override
  Future<void> cancelScan(String taskId) => frb.cancelScan(taskId: taskId);
}

final scanRepositoryProvider = Provider<ScanRepository>(
  (ref) => const FrbScanRepository(),
);

/// 与 Rust `task_manager::status` 对齐的任务状态。
enum ScanStatus {
  idle('idle'),
  queued('queued'),
  running('running'),
  paused('paused'),
  cancelling('cancelling'),
  cancelled('cancelled'),
  completed('completed'),
  failed('failed');

  const ScanStatus(this.wire);
  final String wire;

  bool get isTerminal =>
      this == cancelled || this == completed || this == failed;

  static ScanStatus parse(String wire) => ScanStatus.values.firstWhere(
    (s) => s.wire == wire,
    orElse: () => ScanStatus.failed,
  );

  String get labelZh => switch (this) {
    ScanStatus.idle => '未开始',
    ScanStatus.queued => '排队中',
    ScanStatus.running => '扫描中',
    ScanStatus.paused => '已暂停',
    ScanStatus.cancelling => '取消中',
    ScanStatus.cancelled => '已取消',
    ScanStatus.completed => '已完成',
    ScanStatus.failed => '失败',
  };
}
