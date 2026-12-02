import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/cleanup_api.dart' show defaultQuarantineDir;
import '../../data/scan_api.dart' show defaultDbPath, defaultScanRoot;
import '../../data/settings_api.dart';

/// 设置页（Sprint 4）：默认扫描目录 / 隔离区目录 / 数据库信息。
/// AI 相关设置在 Sprint 5 追加。
class SettingsPage extends ConsumerStatefulWidget {
  const SettingsPage({super.key});

  @override
  ConsumerState<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends ConsumerState<SettingsPage> {
  final _scanRootCtrl = TextEditingController();
  final _quarantineCtrl = TextEditingController();
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    ref.read(settingsMapProvider.future).then(
      (map) {
        if (!mounted) return;
        setState(() {
          _scanRootCtrl.text =
              map[SettingKeys.scanDefaultRoot] ?? defaultScanRoot();
          _quarantineCtrl.text =
              map[SettingKeys.quarantineDir] ?? defaultQuarantineDir();
        });
      },
      onError: (_) {},
    );
  }

  @override
  void dispose() {
    _scanRootCtrl.dispose();
    _quarantineCtrl.dispose();
    super.dispose();
  }

  Future<void> _save(String key, String value, String label) async {
    setState(() => _saving = true);
    try {
      await ref.read(settingsRepositoryProvider).setSetting(
        dbPath: defaultDbPath(),
        key: key,
        value: value,
      );
      ref.invalidate(settingsMapProvider);
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('$label 已保存')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('保存失败：$e')));
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Scaffold(
      appBar: AppBar(title: const Text('设置')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text('扫描', style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const Key('set-scan-root'),
                  controller: _scanRootCtrl,
                  decoration: const InputDecoration(
                    labelText: '默认扫描目录',
                    border: OutlineInputBorder(),
                    isDense: true,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton(
                key: const Key('set-save-scan-root'),
                onPressed: _saving
                    ? null
                    : () => _save(
                        SettingKeys.scanDefaultRoot,
                        _scanRootCtrl.text.trim(),
                        '默认扫描目录',
                      ),
                child: const Text('保存'),
              ),
            ],
          ),
          const SizedBox(height: 24),
          Text('清理与隔离区', style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const Key('set-quarantine-dir'),
                  controller: _quarantineCtrl,
                  decoration: const InputDecoration(
                    labelText: '隔离区目录',
                    border: OutlineInputBorder(),
                    isDense: true,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton(
                key: const Key('set-save-quarantine'),
                onPressed: _saving
                    ? null
                    : () => _save(
                        SettingKeys.quarantineDir,
                        _quarantineCtrl.text.trim(),
                        '隔离区目录',
                      ),
                child: const Text('保存'),
              ),
            ],
          ),
          const SizedBox(height: 24),
          Text('关于', style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 8),
          Text(
            '数据库：${defaultDbPath()}',
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: scheme.onSurfaceVariant),
          ),
          const SizedBox(height: 24),
          // Sprint 5 在此追加 AI 设置区块。
          Card(
            key: const Key('settings-ai-placeholder'),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                'AI 分析（接入中…）— 本地模型与云端 API 设置在 Sprint 5 提供',
                style: TextStyle(color: scheme.onSurfaceVariant),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
