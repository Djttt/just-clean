import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/scan_api.dart' show defaultDbPath;
import '../../data/settings_api.dart';

/// 清理方式选择（Sprint 6）：自家隔离区（默认，可恢复）vs 系统回收站。
class CleanupModeCard extends ConsumerWidget {
  const CleanupModeCard({super.key});

  static const _options = <(String, String, String)>[
    ('set-mode-quarantine', '移入隔离区（可恢复）', 'quarantine'),
    ('set-mode-trash', '移入系统回收站', 'native_trash'),
  ];

  Future<void> _set(WidgetRef ref, String mode) async {
    try {
      await ref.read(settingsRepositoryProvider).setSetting(
        dbPath: defaultDbPath(),
        key: SettingKeys.cleanupMode,
        value: mode,
      );
      ref.invalidate(settingsMapProvider);
    } catch (_) {
      // 写失败保持原值即可，用户在下次操作会再看到错误。
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final scheme = Theme.of(context).colorScheme;
    final mapAsync = ref.watch(settingsMapProvider);
    final current = mapAsync.value?[SettingKeys.cleanupMode];
    final mode = (current == null || current.isEmpty) ? 'quarantine' : current;

    return Card(
      key: const Key('settings-mode-card'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('清理方式', style: Theme.of(context).textTheme.titleSmall),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              children: [
                for (final (key, label, wire) in _options)
                  ChoiceChip(
                    key: Key(key),
                    label: Text(label),
                    selected: mode == wire,
                    onSelected: (_) => _set(ref, wire),
                  ),
              ],
            ),
            const SizedBox(height: 8),
            Text(
              mode == 'native_trash'
                  ? '系统回收站模式：文件进入 macOS 废纸篓 / Windows 回收站，'
                        '恢复请在那里操作；本应用记录去向与哈希以便审计。'
                  : '隔离区模式（推荐）：文件移入本应用隔离区，'
                        '可在「隔离区」页一键恢复或彻底删除。',
              style: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: scheme.onSurfaceVariant),
            ),
          ],
        ),
      ),
    );
  }
}
