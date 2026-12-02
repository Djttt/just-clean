import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../data/scan_api.dart';
import '../../data/settings_api.dart';
import '../../shared/utils/format.dart';
import '../session/session_controller.dart';
import 'scan_controller.dart';

/// F02 磁盘扫描页：授权目录 → 后台扫描 → 进度/暂停/继续/取消 →
/// 完成后一键分析并进入结果页（Sprint 4 拆分）。
class ScanPage extends ConsumerStatefulWidget {
  const ScanPage({super.key});

  @override
  ConsumerState<ScanPage> createState() => _ScanPageState();
}

class _ScanPageState extends ConsumerState<ScanPage> {
  late final TextEditingController _rootCtrl;

  @override
  void initState() {
    super.initState();
    _rootCtrl = TextEditingController(text: defaultScanRoot());
    // 设置里的默认扫描目录（若有）覆盖占位默认值。
    ref.read(settingsMapProvider.future).then(
      (map) {
        final custom = map[SettingKeys.scanDefaultRoot];
        if (custom != null && custom.isNotEmpty && mounted) {
          _rootCtrl.text = custom;
        }
      },
      onError: (_) {},
    );
  }

  @override
  void dispose() {
    _rootCtrl.dispose();
    super.dispose();
  }

  Future<void> _analyzeAndGo(String taskId) async {
    final ok = await ref
        .read(sessionControllerProvider.notifier)
        .startAnalysis(taskId);
    if (ok && mounted) context.go('/results');
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(scanControllerProvider);
    final controller = ref.read(scanControllerProvider.notifier);
    final session = ref.watch(sessionControllerProvider);
    final snap = state.snapshot;
    final status = state.status;
    final scheme = Theme.of(context).colorScheme;

    return Scaffold(
      appBar: AppBar(title: const Text('磁盘扫描')),
      body: SingleChildScrollView(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      key: const Key('scan-root-field'),
                      controller: _rootCtrl,
                      enabled: !state.active && !state.starting,
                      decoration: const InputDecoration(
                        labelText: '扫描目录（用户授权）',
                        border: OutlineInputBorder(),
                      ),
                    ),
                  ),
                  const SizedBox(width: 12),
                  FilledButton(
                    key: const Key('scan-start-button'),
                    onPressed: (state.active || state.starting)
                        ? null
                        : () => controller.startScan(_rootCtrl.text.trim()),
                    child: const Text('开始扫描'),
                  ),
                ],
              ),
              const SizedBox(height: 16),
              Row(
                children: [
                  Chip(label: Text(status.labelZh)),
                  const Spacer(),
                  if (status == ScanStatus.running)
                    OutlinedButton(
                      key: const Key('scan-pause-button'),
                      onPressed: controller.pause,
                      child: const Text('暂停'),
                    ),
                  if (status == ScanStatus.paused)
                    OutlinedButton(
                      key: const Key('scan-resume-button'),
                      onPressed: controller.resume,
                      child: const Text('继续'),
                    ),
                  if (state.active)
                    Padding(
                      padding: const EdgeInsets.only(left: 8),
                      child: OutlinedButton(
                        key: const Key('scan-cancel-button'),
                        onPressed: controller.cancel,
                        child: const Text('取消'),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 16),
              if (state.active)
                const LinearProgressIndicator(
                  key: Key('scan-progress'),
                )
              else if (status == ScanStatus.completed)
                ClipRRect(
                  borderRadius: BorderRadius.circular(4),
                  child: LinearProgressIndicator(
                    key: const Key('scan-progress'),
                    value: 1,
                    minHeight: 4,
                  ),
                ),
              if (state.error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 12),
                  child: Text(
                    state.error!,
                    style: TextStyle(color: scheme.error),
                  ),
                ),
              if (snap != null) ...[
                const SizedBox(height: 16),
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '扫描结果',
                          style: Theme.of(context).textTheme.titleSmall,
                        ),
                        const SizedBox(height: 8),
                        Text(
                          '共 ${snap.filesScanned.toInt()} 个文件 · '
                          '${snap.dirsScanned.toInt()} 个目录 · '
                          '${formatBytes(snap.bytesScanned.toInt())} · '
                          '${snap.errorsCount.toInt()} 处错误',
                        ),
                        if (snap.currentPath != null && state.active) ...[
                          const SizedBox(height: 8),
                          Text(
                            '正在扫描：${snap.currentPath}',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.bodySmall,
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
              ],
              if (status == ScanStatus.completed && state.taskId != null) ...[
                const SizedBox(height: 16),
                Row(
                  children: [
                    FilledButton.icon(
                      key: const Key('scan-analyze-button'),
                      icon: const Icon(Icons.auto_awesome),
                      label: Text(
                        session.analyzing ? '分析中…' : '分析并查看结果',
                      ),
                      onPressed: session.analyzing
                          ? null
                          : () => _analyzeAndGo(state.taskId!),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        '分析将计算哈希、发现重复文件并生成清理候选',
                        style: Theme.of(context).textTheme.bodySmall
                            ?.copyWith(color: scheme.onSurfaceVariant),
                      ),
                    ),
                  ],
                ),
                if (session.error != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(
                      session.error!,
                      style: TextStyle(color: scheme.error),
                    ),
                  ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
