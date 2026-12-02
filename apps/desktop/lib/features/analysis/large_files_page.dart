import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../shared/utils/format.dart';
import '../../shared/utils/labels.dart';
import '../../shared/widgets/file_row.dart';
import '../session/session_controller.dart';
import 'analysis_providers.dart';

/// 大文件页（Sprint 4）：最小体积过滤 + 排序 + 分页加载。
class LargeFilesPage extends ConsumerStatefulWidget {
  const LargeFilesPage({super.key});

  @override
  ConsumerState<LargeFilesPage> createState() => _LargeFilesPageState();
}

class _LargeFilesPageState extends ConsumerState<LargeFilesPage> {
  final _minSizeCtrl = TextEditingController(text: '0');
  String _sortBy = 'size_desc';
  int _limit = 50;

  @override
  void dispose() {
    _minSizeCtrl.dispose();
    super.dispose();
  }

  int get _minBytes {
    final miB = double.tryParse(_minSizeCtrl.text.trim()) ?? 0;
    return (miB * 1024 * 1024).round();
  }

  @override
  Widget build(BuildContext context) {
    final taskId = ref.watch(currentTaskIdProvider);
    final scheme = Theme.of(context).colorScheme;

    if (taskId == null) {
      return Scaffold(
        appBar: AppBar(title: const Text('大文件')),
        body: Center(
          child: FilledButton(
            onPressed: () => context.go('/scan'),
            child: const Text('还没有扫描，先去扫描'),
          ),
        ),
      );
    }

    final files = ref.watch(
      largeFilesProvider(
        (taskId, (minBytes: _minBytes, sortBy: _sortBy, limit: _limit)),
      ),
    );

    return Scaffold(
      appBar: AppBar(title: const Text('大文件')),
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 0),
            child: Row(
              children: [
                SizedBox(
                  width: 140,
                  child: TextField(
                    key: const Key('lf-minsize-field'),
                    controller: _minSizeCtrl,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: '≥ MiB',
                      border: OutlineInputBorder(),
                      isDense: true,
                    ),
                    onSubmitted: (_) => setState(() {}),
                  ),
                ),
                const SizedBox(width: 12),
                DropdownButton<String>(
                  key: const Key('lf-sort-dd'),
                  value: _sortBy,
                  items: [
                    for (final (label, wire) in largeFileSorts)
                      DropdownMenuItem(value: wire, child: Text(label)),
                  ],
                  onChanged: (v) => setState(() => _sortBy = v ?? 'size_desc'),
                ),
                const Spacer(),
                FilledButton.tonal(
                  key: const Key('lf-apply-button'),
                  onPressed: () => setState(() {}),
                  child: const Text('查询'),
                ),
              ],
            ),
          ),
          Expanded(
            child: files.when(
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Center(
                child: Text('读取失败：$e', style: TextStyle(color: scheme.error)),
              ),
              data: (rows) => rows.isEmpty
                  ? const Center(child: Text('没有符合条件的文件'))
                  : ListView.separated(
                      padding: const EdgeInsets.all(16),
                      itemCount: rows.length + 1,
                      separatorBuilder: (_, _) => const Divider(height: 1),
                      itemBuilder: (context, i) {
                        if (i == rows.length) {
                          return Padding(
                            padding: const EdgeInsets.symmetric(
                                vertical: 12),
                            child: Center(
                              child: OutlinedButton(
                                key: const Key('lf-more-button'),
                                onPressed: rows.length < _limit
                                    ? null
                                    : () => setState(
                                        () => _limit += 50,
                                      ),
                                child: Text(
                                  rows.length < _limit
                                      ? '已全部加载'
                                      : '加载更多（+50）',
                                ),
                              ),
                            ),
                          );
                        }
                        final f = rows[i];
                        return Padding(
                          padding: const EdgeInsets.symmetric(
                              horizontal: 4, vertical: 6),
                          child: FileRow(
                            key: Key('lf-row-${f.id}'),
                            title: f.name,
                            subtitle: f.path,
                            trailing: formatBytes(f.sizeBytes.toInt()),
                          ),
                        );
                      },
                    ),
            ),
          ),
        ],
      ),
    );
  }
}
