import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/ai_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../data/settings_api.dart';
import '../ai/ai_controller.dart';

/// AI 设置键（与 Rust ai_runtime::service 常量一一对应）。
abstract final class AiKeys {
  static const cloudEnabled = 'ai.cloud_enabled';
  static const provider = 'ai.provider';
  static const baseUrl = 'ai.base_url';
  static const model = 'ai.model';
  static const apiKey = 'ai.api_key';
}

/// 设置页 AI 区块（Sprint 5）：云开关 / 双协议选择 / 端点 / Key / 本地模型。
class AiSettingsCard extends ConsumerStatefulWidget {
  const AiSettingsCard({super.key});

  @override
  ConsumerState<AiSettingsCard> createState() => _AiSettingsCardState();
}

class _AiSettingsCardState extends ConsumerState<AiSettingsCard> {
  final _baseUrlCtrl = TextEditingController();
  final _modelCtrl = TextEditingController();
  final _keyCtrl = TextEditingController();
  bool _enabled = false;
  String _provider = 'anthropic';
  bool _loading = true;
  bool _saving = false;
  String? _testResult;
  bool _testOk = false;

  @override
  void initState() {
    super.initState();
    ref.read(settingsMapProvider.future).then(
      (map) {
        if (!mounted) return;
        setState(() {
          _enabled = map[AiKeys.cloudEnabled] == 'true';
          _provider = map[AiKeys.provider] ?? 'anthropic';
          _baseUrlCtrl.text = map[AiKeys.baseUrl] ?? '';
          _modelCtrl.text = map[AiKeys.model] ?? '';
          _keyCtrl.text = map[AiKeys.apiKey] ?? '';
          _loading = false;
        });
      },
      onError: (_) {
        if (mounted) setState(() => _loading = false);
      },
    );
    ref.read(aiControllerProvider.notifier).loadModel();
  }

  @override
  void dispose() {
    _baseUrlCtrl.dispose();
    _modelCtrl.dispose();
    _keyCtrl.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() => _saving = true);
    final repo = ref.read(settingsRepositoryProvider);
    final db = defaultDbPath();
    final entries = <String, String>{
      AiKeys.cloudEnabled: _enabled ? 'true' : 'false',
      AiKeys.provider: _provider,
      AiKeys.baseUrl: _baseUrlCtrl.text.trim(),
      AiKeys.model: _modelCtrl.text.trim(),
      AiKeys.apiKey: _keyCtrl.text.trim(),
    };
    try {
      for (final e in entries.entries) {
        await repo.setSetting(dbPath: db, key: e.key, value: e.value);
      }
      ref.invalidate(settingsMapProvider);
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('AI 设置已保存')));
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

  Future<void> _testConnection() async {
    setState(() {
      _testResult = null;
      _saving = true;
    });
    try {
      final out = await ref
          .read(aiRepositoryProvider)
          .testCloud(dbPath: defaultDbPath());
      if (mounted) {
        setState(() {
          _testOk = true;
          _testResult = '连接成功：$out';
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _testOk = false;
          _testResult = '$e';
        });
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final aiState = ref.watch(aiControllerProvider);
    final model = aiState.model;

    return Card(
      key: const Key('settings-ai-card'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('AI 分析', style: Theme.of(context).textTheme.titleSmall),
            const SizedBox(height: 4),
            Text(
              '断网也能用：本地启发式分析永远可用。云端分析仅在启用并配置 Key 后发起，'
              '只上传脱敏元数据（类型/大小/目录类别），不上传文件名和内容。',
              style: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: scheme.onSurfaceVariant),
            ),
            const SizedBox(height: 8),
            if (_loading)
              const LinearProgressIndicator()
            else ...[
              SwitchListTile(
                key: const Key('set-ai-cloud-switch'),
                dense: true,
                contentPadding: EdgeInsets.zero,
                title: const Text('启用云端 AI'),
                value: _enabled,
                onChanged: (v) => setState(() => _enabled = v),
              ),
              Row(
                children: [
                  Text('协议', style: Theme.of(context).textTheme.bodyMedium),
                  const SizedBox(width: 12),
                  DropdownButton<String>(
                    key: const Key('set-ai-provider-dd'),
                    value: _provider,
                    items: const [
                      DropdownMenuItem(
                          value: 'anthropic', child: Text('Anthropic')),
                      DropdownMenuItem(
                          value: 'openai', child: Text('OpenAI 兼容')),
                    ],
                    onChanged: (v) =>
                        setState(() => _provider = v ?? 'anthropic'),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              TextField(
                key: const Key('set-ai-base-url'),
                controller: _baseUrlCtrl,
                enabled: !_saving,
                decoration: const InputDecoration(
                  labelText: 'Base URL（留空用官方端点）',
                  border: OutlineInputBorder(),
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                key: const Key('set-ai-model'),
                controller: _modelCtrl,
                enabled: !_saving,
                decoration: const InputDecoration(
                  labelText: '模型名（留空用默认）',
                  border: OutlineInputBorder(),
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                key: const Key('set-ai-key'),
                controller: _keyCtrl,
                enabled: !_saving,
                obscureText: true,
                decoration: const InputDecoration(
                  labelText: 'API Key（MVP 明文存于本地 SQLite）',
                  border: OutlineInputBorder(),
                  isDense: true,
                ),
              ),
              const SizedBox(height: 12),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  FilledButton(
                    key: const Key('set-ai-save'),
                    onPressed: _saving ? null : _save,
                    child: Text(_saving ? '处理中…' : '保存 AI 设置'),
                  ),
                  OutlinedButton(
                    key: const Key('set-ai-test'),
                    onPressed: _saving ? null : _testConnection,
                    child: const Text('测试连接'),
                  ),
                ],
              ),
              if (_testResult != null)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Text(
                    _testResult!,
                    key: const Key('set-ai-test-result'),
                    style: TextStyle(
                      color: _testOk
                          ? const Color(0xFF1B7F3B)
                          : scheme.error,
                    ),
                  ),
                ),
              const Divider(height: 24),
              Row(
                children: [
                  Expanded(
                    child: Text(
                      model == null
                          ? '本地模型：读取中…'
                          : model.downloaded
                              ? '本地模型：${model.name} ${model.version} 已就绪'
                              : '本地模型：${model.name} ${model.version} 未下载（可选）',
                      key: const Key('set-ai-model-status'),
                      style: Theme.of(context).textTheme.bodySmall
                          ?.copyWith(color: scheme.onSurfaceVariant),
                    ),
                  ),
                  OutlinedButton(
                    key: const Key('set-ai-download'),
                    onPressed: aiState.modelBusy
                        ? null
                        : () =>
                            ref.read(aiControllerProvider.notifier).downloadModel(),
                    child: Text(aiState.modelBusy ? '下载中…' : '下载模型'),
                  ),
                ],
              ),
              if (aiState.modelMessage != null)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    aiState.modelMessage!,
                    style: TextStyle(color: scheme.error),
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }
}
