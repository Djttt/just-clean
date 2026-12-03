import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;
import 'scan_api.dart' show defaultDbPath;

/// 设置键（Sprint 4 基础项；AI 键在 Sprint 5 追加）。
abstract final class SettingKeys {
  static const scanDefaultRoot = 'scan.default_root';
  static const quarantineDir = 'cleanup.quarantine_dir';
  /// quarantine | native_trash（Sprint 6）。
  static const cleanupMode = 'cleanup.mode';
  // Sprint 5: ai.provider / ai.base_url / ai.model / ai.api_key / ai.cloud_enabled
  /// 更新源 URL（空 = Rust 默认源，Sprint 7）。
  static const updateFeedUrl = 'update.feed_url';
  /// 首次运行引导是否看过（'true'，Sprint 7）。
  static const uiOnboarded = 'ui.onboarded';
}

/// 设置门面（Sprint 4 设置页）；widget 测试注入 fake，真实实现走 frb。
abstract class SettingsRepository {
  Future<List<frb.ApiSetting>> getSettings({required String dbPath});
  Future<void> setSetting({
    required String dbPath,
    required String key,
    required String value,
  });
}

/// 真实实现 — flutter_rust_bridge 异步函数。
class FrbSettingsRepository implements SettingsRepository {
  const FrbSettingsRepository();

  @override
  Future<List<frb.ApiSetting>> getSettings({required String dbPath}) =>
      frb.getSettings(dbPath: dbPath);

  @override
  Future<void> setSetting({
    required String dbPath,
    required String key,
    required String value,
  }) => frb.setSetting(dbPath: dbPath, key: key, value: value);
}

final settingsRepositoryProvider = Provider<SettingsRepository>(
  (ref) => const FrbSettingsRepository(),
);

/// 全部设置的 key→value 映射（各页读默认值用；写操作后 invalidate）。
final settingsMapProvider = FutureProvider<Map<String, String>>((ref) async {
  final rows = await ref
      .watch(settingsRepositoryProvider)
      .getSettings(dbPath: defaultDbPath());
  return {for (final r in rows) r.key: r.value};
});
