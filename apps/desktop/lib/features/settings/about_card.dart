import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/app_update_api.dart';
import '../../data/cleanup_api.dart' show defaultQuarantineDir;
import '../../data/scan_api.dart' show defaultDbPath;
import '../../data/settings_api.dart';
import '../../src/rust/api.dart' as frb;

/// 关于卡（Sprint 7）：版本号 + 检查更新 + 隔离区一致性检查。
/// 两者都是「点了才有网络/磁盘动作」的只读操作，失败温和展示、不阻塞。
class AboutCard extends ConsumerStatefulWidget {
  const AboutCard({super.key});

  @override
  ConsumerState<AboutCard> createState() => _AboutCardState();
}

class _AboutCardState extends ConsumerState<AboutCard> {
  bool _busy = false;
  String? _updateResult;
  String? _consistencyResult;

  Future<void> _checkUpdate() async {
    setState(() {
      _busy = true;
      _updateResult = '正在检查更新…';
    });
    try {
      final feedUrl =
          ref.read(settingsMapProvider).value?[SettingKeys.updateFeedUrl] ?? '';
      final frb.ApiUpdateInfo info = await ref
          .read(appInfoRepositoryProvider)
          .checkUpdate(feedUrl: feedUrl, currentVersion: kAppVersion);
      if (!mounted) return;
      setState(() {
        _updateResult = info.updateAvailable
            ? '发现新版本 ${info.latest}（当前 ${info.current}）${info.notes}'
            : '已是最新版本（${info.current}）';
      });
    } catch (e) {
      if (mounted) setState(() => _updateResult = '检查更新失败：$e');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _consistencyCheck() async {
    setState(() {
      _busy = true;
      _consistencyResult = '正在检查…';
    });
    try {
      final settings = ref.read(settingsMapProvider).value ?? const {};
      final frb.ApiConsistencyReport report = await ref
          .read(appInfoRepositoryProvider)
          .consistencyCheck(
            dbPath: defaultDbPath(),
            quarantineDir:
                settings[SettingKeys.quarantineDir] ?? defaultQuarantineDir(),
          );
      if (!mounted) return;
      setState(() {
        _consistencyResult = report.ok
            ? '隔离区状态正常：目录与记录一致'
            : '发现不一致：孤儿文件 ${report.orphanFiles.length} · '
                  '记录丢失 ${report.missingFiles.length} · '
                  '未完成操作 ${report.staleOperations.length}';
      });
    } catch (e) {
      if (mounted) setState(() => _consistencyResult = '一致性检查失败：$e');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      key: const Key('about-card'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text('SpacePilot AI',
                    style: Theme.of(context).textTheme.titleSmall),
                const Spacer(),
                Text('v$kAppVersion',
                    key: const Key('about-version'),
                    style: TextStyle(color: scheme.onSurfaceVariant)),
              ],
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                OutlinedButton(
                  key: const Key('about-check-update'),
                  onPressed: _busy ? null : _checkUpdate,
                  child: const Text('检查更新'),
                ),
                OutlinedButton(
                  key: const Key('about-consistency-check'),
                  onPressed: _busy ? null : _consistencyCheck,
                  child: const Text('一致性检查'),
                ),
              ],
            ),
            if (_updateResult != null) ...[
              const SizedBox(height: 8),
              Text(
                _updateResult!,
                key: const Key('about-update-result'),
                style: TextStyle(color: scheme.onSurfaceVariant),
              ),
            ],
            if (_consistencyResult != null) ...[
              const SizedBox(height: 4),
              Text(
                _consistencyResult!,
                key: const Key('about-consistency-result'),
                style: TextStyle(color: scheme.onSurfaceVariant),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
