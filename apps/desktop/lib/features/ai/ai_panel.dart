import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../shared/utils/format.dart';
import 'ai_controller.dart';

/// 结果页 AI 区（Sprint 5）：磁盘摘要 + Agent 对话。
/// 离线/未启用时走本地启发式，功能永远可用。
class AiResultsPanel extends ConsumerStatefulWidget {
  const AiResultsPanel({super.key, required this.taskId});

  final String taskId;

  @override
  ConsumerState<AiResultsPanel> createState() => _AiResultsPanelState();
}

class _AiResultsPanelState extends ConsumerState<AiResultsPanel> {
  final _questionCtrl = TextEditingController();

  @override
  void initState() {
    super.initState();
    // 首次进入自动给一份本地摘要（云端只在用户启用后才会真正联网）。
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final state = ref.read(aiControllerProvider);
      if (!state.hasSummary && !state.summaryBusy) {
        ref.read(aiControllerProvider.notifier).summarize(widget.taskId);
      }
    });
  }

  @override
  void dispose() {
    _questionCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(aiControllerProvider);
    final controller = ref.read(aiControllerProvider.notifier);
    final scheme = Theme.of(context).colorScheme;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Card(
          key: const Key('ai-summary-card'),
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(Icons.auto_awesome,
                        size: 18, color: scheme.primary),
                    const SizedBox(width: 6),
                    Text('AI 磁盘摘要',
                        style: Theme.of(context).textTheme.titleSmall),
                    const Spacer(),
                    if (state.hasSummary)
                      Chip(
                        key: const Key('ai-provider-badge'),
                        label: Text(aiProviderLabel(state.summary!.provider)),
                        visualDensity: VisualDensity.compact,
                      ),
                    const SizedBox(width: 8),
                    OutlinedButton(
                      key: const Key('ai-summarize-button'),
                      onPressed: state.summaryBusy
                          ? null
                          : () => controller.summarize(widget.taskId),
                      child: Text(state.summaryBusy ? '生成中…' : '重新生成'),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                if (state.summaryBusy) ...[
                  const LinearProgressIndicator(),
                  const SizedBox(height: 8),
                ],
                if (state.summaryError != null)
                  Text(state.summaryError!,
                      style: TextStyle(color: scheme.error)),
                if (state.hasSummary) ...[
                  Text(state.summary!.explanation ?? '（无解释文本）'),
                  const SizedBox(height: 8),
                  _ConfidenceRow(confidence: state.summary!.confidence),
                ] else if (!state.summaryBusy && state.summaryError == null)
                  Text('点击「重新生成」获取空间摘要与建议。',
                      style: TextStyle(color: scheme.onSurfaceVariant)),
              ],
            ),
          ),
        ),
        const SizedBox(height: 12),
        Card(
          key: const Key('ai-chat-card'),
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('ai-chat-field'),
                        controller: _questionCtrl,
                        enabled: !state.chatBusy,
                        decoration: const InputDecoration(
                          labelText: '问问 AI（它只能建议，不能删文件）',
                          border: OutlineInputBorder(),
                          isDense: true,
                        ),
                        onChanged: (_) => setState(() {}),
                        onSubmitted: (v) {
                          if (v.trim().isNotEmpty) {
                            controller.ask(widget.taskId, v.trim());
                          }
                        },
                      ),
                    ),
                    const SizedBox(width: 8),
                    FilledButton(
                      key: const Key('ai-ask-button'),
                      onPressed: state.chatBusy ||
                              _questionCtrl.text.trim().isEmpty
                          ? null
                          : () =>
                              controller.ask(widget.taskId, _questionCtrl.text.trim()),
                      child: const Text('提问'),
                    ),
                  ],
                ),
                if (state.chatBusy) ...[
                  const SizedBox(height: 8),
                  const LinearProgressIndicator(),
                ],
                if (state.chatError != null) ...[
                  const SizedBox(height: 8),
                  Text(state.chatError!,
                      style: TextStyle(color: scheme.error)),
                ],
                if (state.reply != null) ...[
                  const SizedBox(height: 8),
                  Container(
                    key: const Key('ai-reply-card'),
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: scheme.surfaceContainerHighest
                          .withValues(alpha: 0.5),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(state.reply!.text),
                        if (state.reply!.planId != null) ...[
                          const SizedBox(height: 4),
                          Text(
                            '已生成清理计划（去清理中心确认后执行）',
                            style: Theme.of(context).textTheme.bodySmall
                                ?.copyWith(color: scheme.primary),
                          ),
                        ],
                      ],
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// 置信度条 + 百分比。
class _ConfidenceRow extends StatelessWidget {
  const _ConfidenceRow({required this.confidence});

  final double? confidence;

  @override
  Widget build(BuildContext context) {
    final c = (confidence ?? 0).clamp(0.0, 1.0);
    return Row(
      children: [
        Expanded(
          child: ClipRRect(
            borderRadius: BorderRadius.circular(4),
            child: LinearProgressIndicator(value: c, minHeight: 6),
          ),
        ),
        const SizedBox(width: 8),
        Text('置信度 ${formatFraction(c)}', key: const Key('ai-confidence')),
      ],
    );
  }
}
