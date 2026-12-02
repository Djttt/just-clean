import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/scan_api.dart';
import '../../shared/utils/format.dart';
import '../analysis/analysis_panel.dart';
import 'scan_controller.dart';

/// F02 磁盘扫描页（Sprint 1）：授权目录 → 后台扫描 → 进度/暂停/继续/取消 → 结果统计。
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
  }

  @override
  void dispose() {
    _rootCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(scanControllerProvider);
    final controller = ref.read(scanControllerProvider.notifier);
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
              if (state.active) const LinearProgressIndicator(),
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
              // Sprint 2：扫描完成后解锁文件分析。
              if (status == ScanStatus.completed && state.taskId != null)
                AnalysisPanel(taskId: state.taskId!),
            ],
          ),
        ),
      ),
    );
  }
}
