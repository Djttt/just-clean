import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;

/// 默认隔离区：数据库旁边的 `quarantine/` 目录。
String defaultQuarantineDir() {
  final sep = Platform.pathSeparator;
  final env = Platform.environment;
  final home = env['HOME'] ?? env['USERPROFILE'] ?? '.';
  return '$home$sep.spacepilot${sep}quarantine';
}

/// 安全清理门面（Sprint 3）；widget 测试注入 fake，真实实现走 frb。
abstract class CleanupRepository {
  /// 计划预览（只读）：哪些项可清理、哪些被过滤及原因。
  Future<frb.ApiCleanupPreview> previewCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
  });

  /// 执行清理；`confirm` 必须来自用户确认。
  /// `mode`: quarantine（默认，自家隔离区）| native_trash（系统回收站，Sprint 6）。
  Future<frb.ApiCleanupExecution> executeCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
    required String quarantineDir,
    required bool confirm,
    String mode = 'quarantine',
  });

  /// 隔离区列表（`status` 过滤，null = 全部）。
  Future<List<frb.ApiQuarantineItem>> listQuarantine({
    required String dbPath,
    String? status,
    int limit = 100,
  });

  /// 恢复隔离文件。
  Future<frb.ApiQuarantineItem> restoreQuarantine({
    required String dbPath,
    required String itemId,
  });

  /// 彻底删除隔离文件。
  Future<frb.ApiQuarantineItem> purgeQuarantine({
    required String dbPath,
    required String itemId,
  });

  /// 操作日志（最近优先，Sprint 4 清理中心）。
  Future<List<frb.ApiCleanupOperation>> listOperations({
    required String dbPath,
    int limit = 20,
  });
}

/// 真实实现 — flutter_rust_bridge 异步函数（Rust 线程池执行）。
class FrbCleanupRepository implements CleanupRepository {
  const FrbCleanupRepository();

  @override
  Future<frb.ApiCleanupPreview> previewCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
  }) => frb.previewCleanup(
    dbPath: dbPath,
    taskId: taskId,
    candidateIds: candidateIds,
  );

  @override
  Future<frb.ApiCleanupExecution> executeCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
    required String quarantineDir,
    required bool confirm,
    String mode = 'quarantine',
  }) => frb.executeCleanup(
    dbPath: dbPath,
    taskId: taskId,
    candidateIds: candidateIds,
    quarantineDir: quarantineDir,
    confirm: confirm,
    mode: mode,
  );

  @override
  Future<List<frb.ApiQuarantineItem>> listQuarantine({
    required String dbPath,
    String? status,
    int limit = 100,
  }) => frb.listQuarantine(dbPath: dbPath, status: status, limit: limit);

  @override
  Future<frb.ApiQuarantineItem> restoreQuarantine({
    required String dbPath,
    required String itemId,
  }) => frb.restoreQuarantine(dbPath: dbPath, itemId: itemId);

  @override
  Future<frb.ApiQuarantineItem> purgeQuarantine({
    required String dbPath,
    required String itemId,
  }) => frb.purgeQuarantine(dbPath: dbPath, itemId: itemId);

  @override
  Future<List<frb.ApiCleanupOperation>> listOperations({
    required String dbPath,
    int limit = 20,
  }) => frb.listCleanupOperations(dbPath: dbPath, limit: limit);
}

final cleanupRepositoryProvider = Provider<CleanupRepository>(
  (ref) => const FrbCleanupRepository(),
);
