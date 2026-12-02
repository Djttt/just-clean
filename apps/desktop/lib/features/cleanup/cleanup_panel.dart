import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/cleanup_api.dart' show defaultQuarantineDir;
import '../../shared/utils/format.dart';
import '../analysis/analysis_controller.dart';
import 'cleanup_controller.dart';

/// Sprint 3 安全清理面板：勾选候选 → 预览 → 确认弹窗 → 移入隔离区；
/// 隔离区列表支持恢复 / 彻底删除（规则永不删文件，用户说了算）。
class CleanupPanel extends ConsumerStatefulWidget {
  const CleanupPanel({super.key, required this.taskId});

  final String taskId;

  @override
  ConsumerState<CleanupPanel> createState() => _CleanupPanelState();
}

class _CleanupPanelState extends ConsumerState<CleanupPanel> {
  @override
  void initState() {
    super.initState();
    // 首帧后拉一次隔离区列表。
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        ref.read(cleanupControllerProvider.notifier).loadQuarantine();
      }
    });
  }

  Future<void> _startCleanup(List<String> ids) async {
    final controller = ref.read(cleanupControllerProvider.notifier);
    final pv = await controller.preview(widget.taskId, ids);
    if (pv == null || !mounted) return;
    final rejected = pv.items.where((i) => !i.include).toList();
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('确认清理'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              '将 ${pv.includedCount.toInt()} 个文件移入隔离区，'
              '约 ${formatBytes(pv.estimatedBytes.toInt())}。随时可恢复。',
            ),
            if (rejected.isNotEmpty) ...[
              const SizedBox(height: 8),
              for (final r in rejected)
                Text(
                  '跳过 ${r.name}：${r.rejectReason ?? ''}',
                  style: Theme.of(ctx).textTheme.bodySmall,
                ),
            ],
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('取消'),
          ),
          FilledButton(
            key: const Key('cleanup-confirm-button'),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('确认清理'),
          ),
        ],
      ),
    );
    if (confirmed == true) {
      await controller.execute(widget.taskId, ids);
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(cleanupControllerProvider);
    final controller = ref.read(cleanupControllerProvider.notifier);
    final scheme = Theme.of(context).colorScheme;
    final candidates = ref.watch(
      analysisControllerProvider.select((s) => s.candidates),
    );
    final quarantined = state.quarantine
        .where((q) => q.status == 'quarantined')
        .toList();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 8),
        Card(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('安全清理', style: Theme.of(context).textTheme.titleSmall),
                const SizedBox(height: 8),
                if (candidates.isEmpty)
                  Text(
                    '没有候选文件',
                    style: TextStyle(color: scheme.onSurfaceVariant),
                  )
                else
                  for (final c in candidates)
                    Row(
                      children: [
                        Checkbox(
                          key: Key('cleanup-check-${c.id}'),
                          value: state.selection.contains(c.id),
                          onChanged: state.busy
                              ? null
                              : (_) => controller.toggle(c.id),
                        ),
                        Expanded(
                          child: Text(
                            '${c.name} · ${_riskLabel(c.riskLevel)} · '
                            '${formatBytes(c.estimatedBytes.toInt())}',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ],
                    ),
                const SizedBox(height: 8),
                Row(
                  children: [
                    FilledButton(
                      key: const Key('cleanup-run-button'),
                      onPressed: state.busy || state.selection.isEmpty
                          ? null
                          : () => _startCleanup(state.selection.toList()),
                      child: Text(
                        state.busy ? '清理中…' : '清理 ${state.selection.length} 项',
                      ),
                    ),
                    const SizedBox(width: 8),
                    if (state.lastExecution != null)
                      Expanded(
                        child: Text(
                          '已隔离 ${state.lastExecution!.quarantinedCount.toInt()} 个文件 · '
                          '约 ${formatBytes(state.lastExecution!.actualBytes.toInt())}'
                          '${state.lastExecution!.failedCount.toInt() > 0 ? ' · ${state.lastExecution!.failedCount.toInt()} 项失败' : ''}',
                          style: TextStyle(color: scheme.primary),
                        ),
                      ),
                  ],
                ),
                if (state.error != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(
                      state.error!,
                      style: TextStyle(color: scheme.error),
                    ),
                  ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 8),
        Card(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '隔离区（${quarantined.length}）',
                  style: Theme.of(context).textTheme.titleSmall,
                ),
                const SizedBox(height: 4),
                if (quarantined.isEmpty)
                  Text('空空如也', style: TextStyle(color: scheme.onSurfaceVariant))
                else
                  for (final q in quarantined)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 2),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  '${_basename(q.originalPath)} · '
                                  '${formatBytes(q.fileSize.toInt())}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                                Text(
                                  q.originalPath,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context).textTheme.bodySmall
                                      ?.copyWith(
                                        color: scheme.onSurfaceVariant,
                                      ),
                                ),
                              ],
                            ),
                          ),
                          OutlinedButton(
                            key: Key('cleanup-restore-${q.id}'),
                            onPressed: state.busy
                                ? null
                                : () => controller.restore(q.id),
                            child: const Text('恢复'),
                          ),
                          const SizedBox(width: 6),
                          OutlinedButton(
                            key: Key('cleanup-purge-${q.id}'),
                            onPressed: state.busy
                                ? null
                                : () => controller.purge(q.id),
                            child: const Text('删除'),
                          ),
                        ],
                      ),
                    ),
                TextButton(
                  onPressed: state.busy ? null : controller.loadQuarantine,
                  child: const Text('刷新隔离区'),
                ),
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: Text(
                    '隔离区：${defaultQuarantineDir()}',
                    style: Theme.of(context).textTheme.bodySmall
                        ?.copyWith(color: scheme.onSurfaceVariant),
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

String _basename(String path) {
  final parts = path.split(RegExp(r'[/\\]'));
  return parts.isEmpty ? path : parts.last;
}

String _riskLabel(String wire) => switch (wire) {
  'safe' => '安全',
  'low' => '低风险',
  'medium' => '中风险',
  'high' => '高风险',
  'blocked' => '禁止',
  _ => wire,
};
