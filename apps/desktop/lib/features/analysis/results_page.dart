import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../shared/utils/format.dart';
import '../../shared/widgets/category_donut.dart';
import '../../shared/widgets/file_row.dart';
import '../session/session_controller.dart';
import 'analysis_providers.dart';

/// 扫描结果页（Sprint 4）：汇总 + 空间占用甜甜圈 + 各专项页入口。
class ResultsPage extends ConsumerWidget {
  const ResultsPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final taskId = ref.watch(currentTaskIdProvider);
    if (taskId == null) {
      return Scaffold(
        appBar: AppBar(title: const Text('扫描结果')),
        body: Center(
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              const Text('还没有可用的扫描结果'),
              const SizedBox(height: 12),
              FilledButton(
                key: const Key('results-cta-scan'),
                onPressed: () => context.go('/scan'),
                child: const Text('去做一次扫描'),
              ),
            ],
          ),
        ),
      );
    }

    final session = ref.watch(sessionControllerProvider);
    final stats = ref.watch(categoryStatsProvider(taskId));
    final large = ref.watch(
      largeFilesProvider((taskId, (minBytes: 0, sortBy: 'size_desc', limit: 5))),
    );
    final dups = ref.watch(duplicateGroupsProvider(taskId));
    final cands = ref.watch(candidatesProvider((taskId, null)));
    final scheme = Theme.of(context).colorScheme;

    return Scaffold(
      appBar: AppBar(title: const Text('扫描结果')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            key: const Key('results-summary'),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: session.hasAnalysis
                  ? Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('分析汇总',
                            style: Theme.of(context).textTheme.titleSmall),
                        const SizedBox(height: 8),
                        Text(
                          '哈希 ${session.summary!.filesHashed.toInt()} 个 · '
                          '复用 ${session.summary!.hashesReused.toInt()} 个（增量）',
                        ),
                        const SizedBox(height: 4),
                        Text(
                          '重复 ${session.summary!.duplicateGroups.toInt()} 组 / '
                          '${session.summary!.duplicateCopies.toInt()} 个副本 · '
                          '可释放 ${formatBytes(session.summary!.wastedBytes.toInt())}',
                        ),
                        const SizedBox(height: 4),
                        Text(
                          '清理候选 ${session.summary!.candidatesTotal.toInt()} 项 · '
                          '约 ${formatBytes(session.summary!.candidatesBytes.toInt())}'
                          '${session.summary!.hashErrors.toInt() > 0 ? ' · ${session.summary!.hashErrors.toInt()} 个文件未能哈希' : ''}',
                        ),
                      ],
                    )
                  : Text(
                      '这是上次扫描的结果；分析汇总需要重新运行分析才会出现。',
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
            ),
          ),
          const SizedBox(height: 12),
          Card(
            key: const Key('results-donut'),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('空间占用分类',
                      style: Theme.of(context).textTheme.titleSmall),
                  const SizedBox(height: 8),
                  stats.when(
                    loading: () => const SizedBox(
                      height: 80,
                      child: Center(child: CircularProgressIndicator()),
                    ),
                    error: (e, _) => Text('读取分类统计失败',
                        style: TextStyle(color: scheme.error)),
                    data: (rows) => CategoryDonut(stats: rows),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 12),
          _PreviewCard(
            title: '大文件',
            isEmpty: large.value == null || large.value!.isEmpty,
            emptyText: '没有发现文件',
            actionKey: const Key('results-open-large'),
            actionLabel: '查看大文件',
            onAction: () => context.go('/large-files'),
            children: [
              for (final f in large.value ?? const [])
                FileRow(
                  title: f.name,
                  subtitle: f.path,
                  trailing: formatBytes(f.sizeBytes.toInt()),
                ),
            ],
          ),
          const SizedBox(height: 12),
          _PreviewCard(
            title: '重复文件',
            isEmpty: dups.value == null || dups.value!.isEmpty,
            emptyText: '没有发现重复文件',
            actionKey: const Key('results-open-dups'),
            actionLabel: '查看重复文件',
            onAction: () => context.go('/duplicates'),
            children: [
              for (final g in (dups.value ?? const []).take(3))
                FileRow(
                  title: '${g.memberCount.toInt()} × ${formatBytes(g.fileSize.toInt())}',
                  subtitle: 'sha256 ${g.hashPrefix}…',
                  trailing: '可释放 ${formatBytes(g.totalWastedBytes.toInt())}',
                ),
            ],
          ),
          const SizedBox(height: 12),
          _PreviewCard(
            title: '清理候选',
            isEmpty: cands.value == null || cands.value!.isEmpty,
            emptyText: '没有生成候选',
            actionKey: const Key('results-open-cleanup'),
            actionLabel: '去清理中心',
            onAction: () => context.go('/cleanup'),
            children: [
              Text(
                '${cands.value?.length ?? 0} 项候选 · '
                '约 ${formatBytes((cands.value ?? const []).fold<int>(0, (s, c) => s + c.estimatedBytes.toInt()))}',
              ),
            ],
          ),
          const SizedBox(height: 12),
          // Sprint 5 将在此挂载 AI 分析区。
          const AiResultsSlot(),
        ],
      ),
    );
  }
}

class _PreviewCard extends StatelessWidget {
  const _PreviewCard({
    required this.title,
    required this.isEmpty,
    required this.emptyText,
    required this.actionKey,
    required this.actionLabel,
    required this.onAction,
    required this.children,
  });

  final String title;
  final bool isEmpty;
  final String emptyText;
  final Key actionKey;
  final String actionLabel;
  final VoidCallback onAction;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Expanded(
                  child: Text(title,
                      style: Theme.of(context).textTheme.titleSmall),
                ),
                OutlinedButton(
                  key: actionKey,
                  onPressed: onAction,
                  child: Text(actionLabel),
                ),
              ],
            ),
            const SizedBox(height: 8),
            if (isEmpty)
              Text(emptyText,
                  style: TextStyle(color: scheme.onSurfaceVariant)),
            ...children,
          ],
        ),
      ),
    );
  }
}

/// AI 分析区占位（Sprint 5 替换为真实实现）。
class AiResultsSlot extends StatelessWidget {
  const AiResultsSlot({super.key});

  @override
  Widget build(BuildContext context) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Text(
          'AI 分析（接入中…）',
          style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
      ),
    );
  }
}
