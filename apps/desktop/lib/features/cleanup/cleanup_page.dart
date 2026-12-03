import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../shared/utils/format.dart';
import '../../shared/utils/labels.dart';
import '../../shared/widgets/risk_chip.dart';
import '../analysis/analysis_providers.dart';
import '../session/session_controller.dart';
import 'cleanup_confirm.dart';
import 'cleanup_controller.dart';

/// 清理中心（Sprint 4）：候选勾选 → 预览确认 → 完成视图 → 操作日志。
class CleanupPage extends ConsumerStatefulWidget {
  const CleanupPage({super.key});

  @override
  ConsumerState<CleanupPage> createState() => _CleanupPageState();
}

class _CleanupPageState extends ConsumerState<CleanupPage> {
  String? _category;

  Future<void> _startCleanup(String taskId) async {
    final controller = ref.read(cleanupControllerProvider.notifier);
    final ids = ref.read(cleanupControllerProvider).selection.toList();
    if (ids.isEmpty) return;
    final pv = await controller.preview(taskId, ids);
    if (pv == null || !mounted) return;
    if (!await showCleanupConfirmDialog(context, pv)) return;
    final ok = await controller.execute(taskId, ids);
    if (!mounted) return;
    if (ok) {
      refreshAfterCleanup(ref);
    }
  }

  @override
  Widget build(BuildContext context) {
    final taskId = ref.watch(currentTaskIdProvider);
    final scheme = Theme.of(context).colorScheme;
    if (taskId == null) {
      return Scaffold(
        appBar: AppBar(title: const Text('清理中心')),
        body: Center(
          child: FilledButton(
            onPressed: () => context.go('/scan'),
            child: const Text('还没有扫描，先去扫描'),
          ),
        ),
      );
    }

    final state = ref.watch(cleanupControllerProvider);
    final candidatesAsync = ref.watch(candidatesProvider((taskId, _category)));
    final opsAsync = ref.watch(cleanupOpsProvider);
    final candidates = candidatesAsync.value ?? const [];
    final ex = state.lastExecution;

    return Scaffold(
      appBar: AppBar(title: const Text('清理中心')),
      body: RefreshIndicator(
        onRefresh: () async => refreshAfterCleanup(ref),
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            Wrap(
              spacing: 8,
              children: [
                for (final (label, wire) in categoryFilters)
                  ChoiceChip(
                    key: Key('cleanup-filter-$label'),
                    label: Text(label),
                    selected: _category == wire,
                    onSelected: (_) => setState(() => _category = wire),
                  ),
              ],
            ),
            const SizedBox(height: 12),
            Card(
              key: const Key('cleanup-candidates-card'),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Text('清理候选',
                            style: Theme.of(context).textTheme.titleSmall),
                        const Spacer(),
                        TextButton(
                          key: const Key('cleanup-select-all'),
                          onPressed: candidates.isEmpty || state.busy
                              ? null
                              : () => ref
                                  .read(cleanupControllerProvider.notifier)
                                  .selectAll(candidates.map((c) => c.id)),
                          child: const Text('全选本页'),
                        ),
                        TextButton(
                          key: const Key('cleanup-clear-button'),
                          onPressed: state.busy
                              ? null
                              : () => ref
                                  .read(cleanupControllerProvider.notifier)
                                  .clearSelection(),
                          child: const Text('清空'),
                        ),
                      ],
                    ),
                    if (candidatesAsync.isLoading)
                      const Padding(
                        padding: EdgeInsets.all(16),
                        child: Center(child: CircularProgressIndicator()),
                      )
                    else if (candidates.isEmpty)
                      Text('没有候选文件',
                          style:
                              TextStyle(color: scheme.onSurfaceVariant))
                    else
                      for (final c in candidates)
                        Row(
                          children: [
                            Checkbox(
                              key: Key('cleanup-check-${c.id}'),
                              value: state.selection.contains(c.id),
                              onChanged: state.busy
                                  ? null
                                  : (_) => ref
                                      .read(cleanupControllerProvider.notifier)
                                      .toggle(c.id),
                            ),
                            RiskChip(risk: c.riskLevel),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Column(
                                crossAxisAlignment:
                                    CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    '${categoryLabel(c.category)} · ${c.name}',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                  Text(
                                    c.reason ?? c.path,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: Theme.of(context)
                                        .textTheme
                                        .bodySmall
                                        ?.copyWith(
                                          color: scheme.onSurfaceVariant,
                                        ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 8),
                            Text(formatBytes(c.estimatedBytes.toInt())),
                          ],
                        ),
                    const SizedBox(height: 8),
                    Row(
                      children: [
                        FilledButton(
                          key: const Key('cleanup-run-button'),
                          onPressed:
                              state.busy || state.selection.isEmpty
                              ? null
                              : () => _startCleanup(taskId),
                          child: Text(
                            state.busy
                                ? '清理中…'
                                : '清理 ${state.selection.length} 项',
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
            if (ex != null) ...[
              const SizedBox(height: 12),
              Card(
                key: const Key('cleanup-done-card'),
                child: Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          Icon(
                            ex.failedCount.toInt() > 0
                                ? Icons.warning_amber
                                : Icons.check_circle_outline,
                            color: ex.failedCount.toInt() > 0
                                ? scheme.tertiary
                                : const Color(0xFF1B7F3B),
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Text(
                              '清理完成：'
                              '${ex.operationType == 'native_trash' ? '移入系统回收站' : '隔离'} '
                              '${ex.quarantinedCount.toInt()} 个文件 · '
                              '释放约 ${formatBytes(ex.actualBytes.toInt())}'
                              '${ex.failedCount.toInt() > 0 ? ' · ${ex.failedCount.toInt()} 项失败' : ''}',
                              style:
                                  Theme.of(context).textTheme.titleSmall,
                            ),
                          ),
                        ],
                      ),
                      if (ex.failures.isNotEmpty) ...[
                        const SizedBox(height: 6),
                        for (final f in ex.failures)
                          Text(
                            '失败：${f.path}（${f.error}）',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.bodySmall,
                          ),
                      ],
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          OutlinedButton(
                            key: const Key('cleanup-go-quarantine'),
                            onPressed: () => context.go('/quarantine'),
                            child: const Text('查看隔离区'),
                          ),
                          const SizedBox(width: 8),
                          TextButton(
                            onPressed: () => ref
                                .read(cleanupControllerProvider.notifier)
                                .resetDone(),
                            child: const Text('收起'),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ],
            const SizedBox(height: 12),
            Card(
              key: const Key('cleanup-ops-card'),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Text('操作日志',
                            style: Theme.of(context).textTheme.titleSmall),
                        const Spacer(),
                        IconButton(
                          key: const Key('cleanup-ops-refresh'),
                          icon: const Icon(Icons.refresh),
                          tooltip: '刷新',
                          onPressed: () =>
                              ref.invalidate(cleanupOpsProvider),
                        ),
                      ],
                    ),
                    ...opsAsync.when(
                      loading: () => [const Text('读取中…')],
                      error: (e, _) => [
                        Text('读取失败',
                            style: TextStyle(color: scheme.error)),
                      ],
                      data: (rows) => rows.isEmpty
                          ? [
                              Text('暂无操作记录',
                                  style: TextStyle(
                                      color: scheme.onSurfaceVariant),
                              ),
                            ]
                          : [
                              for (final op in rows)
                                Padding(
                                  padding: const EdgeInsets.symmetric(
                                      vertical: 2),
                                  child: Text(
                                    '${op.completedAt != null ? formatDateTime(op.completedAt!) : '—'} · '
                                    '${operationStatusLabel(op.status)} · '
                                    '${formatBytes(op.actualBytes.toInt())}'
                                    '${op.errorMessage != null ? ' · ${op.errorMessage}' : ''}',
                                  ),
                                ),
                            ],
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
