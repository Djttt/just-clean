import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../shared/utils/format.dart';
import '../../src/rust/api.dart' as frb;
import '../cleanup/cleanup_panel.dart';
import 'analysis_controller.dart';

/// Sprint 2 文件分析面板：扫描完成后一键分析，展示
/// 汇总 / 大文件 Top 10 / 分类统计 / 重复组 / 清理候选。
class AnalysisPanel extends ConsumerWidget {
  const AnalysisPanel({super.key, required this.taskId});

  final String taskId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(analysisControllerProvider);
    final controller = ref.read(analysisControllerProvider.notifier);
    final scheme = Theme.of(context).colorScheme;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 16),
        Row(
          children: [
            Text('文件分析', style: Theme.of(context).textTheme.titleMedium),
            const Spacer(),
            FilledButton(
              key: const Key('analysis-run-button'),
              onPressed: state.running ? null : () => controller.run(taskId),
              child: Text(state.running ? '分析中…' : '运行文件分析'),
            ),
          ],
        ),
        if (state.running) ...[
          const SizedBox(height: 8),
          const LinearProgressIndicator(),
        ],
        if (state.error != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(state.error!, style: TextStyle(color: scheme.error)),
          ),
        if (state.hasResult) ...[
          const SizedBox(height: 8),
          _SummaryCard(summary: state.summary!),
          const SizedBox(height: 8),
          _SectionCard(
            title: '大文件 Top ${state.largeFiles.length}',
            isEmpty: state.largeFiles.isEmpty,
            emptyText: '没有发现文件',
            children: [
              for (final f in state.largeFiles)
                _FileLine(
                  title: f.name,
                  subtitle: f.path,
                  trailing: formatBytes(f.sizeBytes.toInt()),
                ),
            ],
          ),
          const SizedBox(height: 8),
          _SectionCard(
            title: '分类统计',
            isEmpty: state.categories.isEmpty,
            emptyText: '没有可统计的文件',
            children: [
              for (final c in state.categories)
                _FileLine(
                  title: _categoryLabel(c.fileType),
                  subtitle: '${c.fileCount.toInt()} 个文件',
                  trailing: formatBytes(c.totalBytes.toInt()),
                ),
            ],
          ),
          const SizedBox(height: 8),
          _SectionCard(
            title: '重复文件组',
            isEmpty: state.duplicates.isEmpty,
            emptyText: '没有发现重复文件',
            children: [
              for (final g in state.duplicates) ...[
                _FileLine(
                  title:
                      '${g.memberCount.toInt()} × ${formatBytes(g.fileSize.toInt())}',
                  subtitle:
                      'sha256 ${g.hashPrefix}… · 可释放 ${formatBytes(g.totalWastedBytes.toInt())}',
                  trailing: '',
                ),
                for (final m in g.members)
                  Padding(
                    padding: const EdgeInsets.only(left: 16),
                    child: _FileLine(
                      title: m.keepRecommended ? '✓ 建议保留 · ${m.name}' : m.name,
                      subtitle: m.path,
                      trailing: '',
                    ),
                  ),
              ],
            ],
          ),
          const SizedBox(height: 8),
          _SectionCard(
            title: '清理候选（${state.candidates.length}）',
            isEmpty: state.candidates.isEmpty,
            emptyText: '没有生成候选',
            children: [
              for (final c in state.candidates) _CandidateLine(candidate: c),
            ],
          ),
          // Sprint 3：勾选 → 确认 → 隔离区。
          CleanupPanel(taskId: taskId),
        ],
      ],
    );
  }
}

class _SummaryCard extends StatelessWidget {
  const _SummaryCard({required this.summary});

  final frb.ApiAnalysisSummary summary;

  @override
  Widget build(BuildContext context) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              '哈希 ${summary.filesHashed.toInt()} 个 · '
              '复用 ${summary.hashesReused.toInt()} 个（增量）',
            ),
            const SizedBox(height: 4),
            Text(
              '重复 ${summary.duplicateGroups.toInt()} 组 / '
              '${summary.duplicateCopies.toInt()} 个副本 · '
              '可释放 ${formatBytes(summary.wastedBytes.toInt())}',
            ),
            const SizedBox(height: 4),
            Text(
              '清理候选 ${summary.candidatesTotal.toInt()} 项 · '
              '约 ${formatBytes(summary.candidatesBytes.toInt())}'
              '${summary.hashErrors.toInt() > 0 ? ' · ${summary.hashErrors.toInt()} 个文件未能哈希' : ''}',
            ),
          ],
        ),
      ),
    );
  }
}

class _SectionCard extends StatelessWidget {
  const _SectionCard({
    required this.title,
    required this.isEmpty,
    required this.emptyText,
    required this.children,
  });

  final String title;
  final bool isEmpty;
  final String emptyText;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: Theme.of(context).textTheme.titleSmall),
            const SizedBox(height: 8),
            if (isEmpty) Text(emptyText),
            ...children,
          ],
        ),
      ),
    );
  }
}

/// 一行「标题 + 灰色路径 + 右侧数值」的紧凑列表行。
class _FileLine extends StatelessWidget {
  const _FileLine({
    required this.title,
    required this.subtitle,
    required this.trailing,
  });

  final String title;
  final String subtitle;
  final String trailing;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title, maxLines: 1, overflow: TextOverflow.ellipsis),
                Text(
                  subtitle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ],
            ),
          ),
          if (trailing.isNotEmpty) ...[
            const SizedBox(width: 8),
            Text(trailing),
          ],
        ],
      ),
    );
  }
}

class _CandidateLine extends StatelessWidget {
  const _CandidateLine({required this.candidate});

  final frb.ApiCleanupCandidate candidate;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        children: [
          Chip(label: Text(_riskLabel(candidate.riskLevel))),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '${_categoryLabel(candidate.category)} · ${candidate.name}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                Text(
                  candidate.reason ?? candidate.path,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          Text(formatBytes(candidate.estimatedBytes.toInt())),
        ],
      ),
    );
  }
}

String _categoryLabel(String wire) => switch (wire) {
  'application_cache' => '应用缓存',
  'temp_file' => '临时文件',
  'installer' => '安装包',
  'dev_dependency' => '开发依赖',
  'dev_environment' => '开发环境',
  'duplicate_file' => '重复文件',
  'large_file' => '大文件',
  'document' => '文档',
  'image' => '图片',
  'video' => '视频',
  'audio' => '音频',
  'archive' => '压缩包',
  'executable' => '程序',
  'file' => '其他文件',
  'directory' => '目录',
  _ => wire,
};

String _riskLabel(String wire) => switch (wire) {
  'safe' => '安全',
  'low' => '低风险',
  'medium' => '中风险',
  'high' => '高风险',
  'blocked' => '禁止',
  _ => wire,
};
