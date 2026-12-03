import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/cleanup_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../shared/utils/format.dart';
import '../../shared/utils/labels.dart';
import '../analysis/analysis_providers.dart';

/// 隔离区页（Sprint 4）：状态过滤、恢复、彻底删除。
class QuarantinePage extends ConsumerStatefulWidget {
  const QuarantinePage({super.key});

  @override
  ConsumerState<QuarantinePage> createState() => _QuarantinePageState();
}

class _QuarantinePageState extends ConsumerState<QuarantinePage> {
  String? _status = 'quarantined';
  bool _busy = false;

  static const _filters = <(String, String?)>[
    ('隔离中', 'quarantined'),
    ('系统回收站', 'trashed'),
    ('已恢复', 'restored'),
    ('已删除', 'purged'),
    ('全部', null),
  ];

  Future<void> _run(Future<Object?> Function() op, String okMessage) async {
    setState(() => _busy = true);
    try {
      await op();
      refreshAfterCleanup(ref);
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(okMessage)));
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<bool> _confirmPurge(String name) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('彻底删除'),
        content: Text('「$name」将被永久删除，无法再恢复。确定吗？'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('取消'),
          ),
          FilledButton(
            key: const Key('q-purge-confirm'),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('永久删除'),
          ),
        ],
      ),
    );
    return ok == true;
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final itemsAsync = ref.watch(quarantineProvider(_status));
    // 合计行始终按「隔离中」统计。
    final active =
        ref.watch(quarantineProvider('quarantined')).value ?? const [];
    final totalBytes =
        active.fold<int>(0, (s, i) => s + i.fileSize.toInt());
    final repo = ref.read(cleanupRepositoryProvider);

    return Scaffold(
      appBar: AppBar(title: const Text('隔离区')),
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 0),
            child: Wrap(
              spacing: 8,
              children: [
                for (final (label, wire) in _filters)
                  ChoiceChip(
                    key: Key('q-filter-${wire ?? 'all'}'),
                    label: Text(label),
                    selected: _status == wire,
                    onSelected: (_) => setState(() => _status = wire),
                  ),
              ],
            ),
          ),
          Expanded(
            child: itemsAsync.when(
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Center(
                child:
                    Text('读取失败：$e', style: TextStyle(color: scheme.error)),
              ),
              data: (rows) => rows.isEmpty
                  ? const Center(child: Text('这里空空如也'))
                  : ListView.separated(
                      padding: const EdgeInsets.all(16),
                      itemCount: rows.length,
                      separatorBuilder: (_, _) => const Divider(height: 1),
                      itemBuilder: (context, i) {
                        final q = rows[i];
                        final name = q.originalPath
                            .split(RegExp(r'[/\\]'))
                            .last;
                        return Padding(
                          padding: const EdgeInsets.symmetric(vertical: 8),
                          child: Row(
                            children: [
                              Expanded(
                                child: Column(
                                  crossAxisAlignment:
                                      CrossAxisAlignment.start,
                                  children: [
                                    Text(
                                      '$name · ${formatBytes(q.fileSize.toInt())}',
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                    Text(
                                      q.originalPath,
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
                              Text(quarantineStatusLabel(q.status)),
                              if (q.status == 'trashed') ...[
                                const SizedBox(width: 6),
                                Text(
                                  '请到系统回收站恢复',
                                  key: Key('q-trashed-hint-${q.id}'),
                                  style: Theme.of(context)
                                      .textTheme
                                      .bodySmall
                                      ?.copyWith(color: scheme.onSurfaceVariant),
                                ),
                              ],
                              if (q.status == 'quarantined') ...[
                                const SizedBox(width: 8),
                                OutlinedButton(
                                  key: Key('q-restore-${q.id}'),
                                  onPressed: _busy
                                      ? null
                                      : () => _run(
                                          () => repo.restoreQuarantine(
                                            dbPath: defaultDbPath(),
                                            itemId: q.id,
                                          ),
                                          '已恢复到原位置',
                                        ),
                                  child: const Text('恢复'),
                                ),
                                const SizedBox(width: 6),
                                OutlinedButton(
                                  key: Key('q-purge-${q.id}'),
                                  onPressed: _busy
                                      ? null
                                      : () async {
                                          if (!await _confirmPurge(name)) {
                                            return;
                                          }
                                          await _run(
                                            () => repo.purgeQuarantine(
                                              dbPath: defaultDbPath(),
                                              itemId: q.id,
                                            ),
                                            '已彻底删除',
                                          );
                                        },
                                  child: const Text('删除'),
                                ),
                              ],
                            ],
                          ),
                        );
                      },
                    ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
            child: Text(
              '隔离中 ${active.length} 项 · 约 ${formatBytes(totalBytes)} · '
              '目录 ${defaultQuarantineDir()}',
              style:
                  Theme.of(context).textTheme.bodySmall?.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
            ),
          ),
        ],
      ),
    );
  }
}
