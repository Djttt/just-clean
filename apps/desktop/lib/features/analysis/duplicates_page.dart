import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../shared/utils/format.dart';
import '../../src/rust/api.dart' as frb;
import '../cleanup/cleanup_confirm.dart';
import '../cleanup/cleanup_controller.dart';
import '../session/session_controller.dart';
import 'analysis_providers.dart';

/// 重复文件页（Sprint 4）：分组展开、默认勾选可删副本、走统一确认清理链。
class DuplicatesPage extends ConsumerStatefulWidget {
  const DuplicatesPage({super.key});

  @override
  ConsumerState<DuplicatesPage> createState() => _DuplicatesPageState();
}

class _DuplicatesPageState extends ConsumerState<DuplicatesPage> {
  /// 勾选的副本 file_entry_id。
  final Set<String> _selected = {};
  bool _seeded = false;

  Future<void> _cleanupSelected(String taskId) async {
    final cands = await ref
        .read(candidatesProvider((taskId, 'duplicate_file')).future)
        .catchError((_) => const <frb.ApiCleanupCandidate>[]);
    final byEntry = {for (final c in cands) c.fileEntryId: c.id};
    final ids = _selected
        .map((e) => byEntry[e])
        .whereType<String>()
        .toList(growable: false);
    if (ids.isEmpty) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('所选副本没有对应候选（可能已被清理）')),
        );
      }
      return;
    }
    final controller = ref.read(cleanupControllerProvider.notifier);
    final pv = await controller.preview(taskId, ids);
    if (pv == null || !mounted) return;
    if (!await showCleanupConfirmDialog(context, pv)) return;
    final ok = await controller.execute(taskId, ids);
    if (!mounted) return;
    if (ok) {
      _selected.clear();
      _seeded = false;
      refreshAfterCleanup(ref);
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('已将 ${ids.length} 个副本移入隔离区'),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final taskId = ref.watch(currentTaskIdProvider);
    final scheme = Theme.of(context).colorScheme;
    if (taskId == null) {
      return Scaffold(
        appBar: AppBar(title: const Text('重复文件')),
        body: Center(
          child: FilledButton(
            onPressed: () => context.go('/scan'),
            child: const Text('还没有扫描，先去扫描'),
          ),
        ),
      );
    }

    final groupsAsync = ref.watch(duplicateGroupsProvider(taskId));
    final cleanupState = ref.watch(cleanupControllerProvider);
    final groups = groupsAsync.value ?? const [];

    // 首次拿到数据：默认勾选所有「非保留建议」成员。
    if (!_seeded && groupsAsync.hasValue) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted || _seeded) return;
        _selected
          ..clear()
          ..addAll(
            groups
                .expand((g) => g.members)
                .where((m) => !m.keepRecommended)
                .map((m) => m.fileEntryId),
          );
        setState(() => _seeded = true);
      });
    }

    return Scaffold(
      appBar: AppBar(title: const Text('重复文件')),
      body: groupsAsync.when(
        loading: () => const Center(child: CircularProgressIndicator()),
        error: (e, _) => Center(
          child: Text('读取失败：$e', style: TextStyle(color: scheme.error)),
        ),
        data: (rows) => rows.isEmpty
            ? const Center(child: Text('没有发现重复文件'))
            : Column(
                children: [
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.all(16),
                      children: [
                        for (final g in rows)
                          Card(
                            key: Key('dup-group-${g.id}'),
                            margin: const EdgeInsets.only(bottom: 8),
                            child: ExpansionTile(
                              initiallyExpanded: rows.length <= 3,
                              title: Text(
                                '${g.memberCount.toInt()} × '
                                '${formatBytes(g.fileSize.toInt())}'
                                ' · 可释放 ${formatBytes(g.totalWastedBytes.toInt())}',
                              ),
                              subtitle: Text(
                                'sha256 ${g.hashPrefix}…',
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                              children: [
                                for (final m in g.members)
                                  CheckboxListTile(
                                    key: Key('dup-check-${m.fileEntryId}'),
                                    dense: true,
                                    controlAffinity:
                                        ListTileControlAffinity.leading,
                                    value: _selected.contains(m.fileEntryId),
                                    onChanged: cleanupState.busy
                                        ? null
                                        : (v) => setState(() {
                                            v == true
                                                ? _selected.add(
                                                    m.fileEntryId,
                                                  )
                                                : _selected.remove(
                                                    m.fileEntryId,
                                                  );
                                          }),
                                    title: Text(
                                      m.name,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                    subtitle: Text(
                                      m.keepRecommended
                                          ? '${m.path}（建议保留）'
                                          : m.path,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                              ],
                            ),
                          ),
                      ],
                    ),
                  ),
                  if (cleanupState.error != null)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: Align(
                        alignment: Alignment.centerLeft,
                        child: Text(
                          cleanupState.error!,
                          style: TextStyle(color: scheme.error),
                        ),
                      ),
                    ),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
                    child: Row(
                      children: [
                        Text('已选 ${_selected.length} 个副本'),
                        const Spacer(),
                        FilledButton(
                          key: const Key('dup-cleanup-button'),
                          onPressed: cleanupState.busy ||
                                  _selected.isEmpty ||
                                  !_seeded
                              ? null
                              : () => _cleanupSelected(taskId),
                          child: Text(
                            cleanupState.busy ? '清理中…' : '清理所选',
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
      ),
    );
  }
}
