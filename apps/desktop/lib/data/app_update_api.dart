import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;

/// 应用版本（与 pubspec `version:` 保持一致；更新检查的比对基准）。
const kAppVersion = '0.1.0';

/// 应用信息门面（Sprint 7）：检查更新 / 隔离区一致性检查。
abstract class AppInfoRepository {
  /// feedUrl 传空串 = 用 Rust 侧默认更新源。
  Future<frb.ApiUpdateInfo> checkUpdate({
    required String feedUrl,
    required String currentVersion,
  });

  Future<frb.ApiConsistencyReport> consistencyCheck({
    required String dbPath,
    required String quarantineDir,
  });
}

/// 真实实现 — frb。
class FrbAppInfoRepository implements AppInfoRepository {
  const FrbAppInfoRepository();

  @override
  Future<frb.ApiUpdateInfo> checkUpdate({
    required String feedUrl,
    required String currentVersion,
  }) => frb.checkUpdate(feedUrl: feedUrl, currentVersion: currentVersion);

  @override
  Future<frb.ApiConsistencyReport> consistencyCheck({
    required String dbPath,
    required String quarantineDir,
  }) => frb.consistencyCheck(dbPath: dbPath, quarantineDir: quarantineDir);
}

final appInfoRepositoryProvider = Provider<AppInfoRepository>(
  (ref) => const FrbAppInfoRepository(),
);
