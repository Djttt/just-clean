import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../data/scan_api.dart' show defaultDbPath;
import '../../data/settings_api.dart';
import '../../shared/utils/format.dart';
import '../../shared/utils/labels.dart';
import '../../shared/widgets/category_donut.dart';
import '../analysis/analysis_providers.dart';
import '../session/session_controller.dart';
import 'providers.dart';
import 'widgets/disk_card.dart';

/// 首页仪表盘（Sprint 4）：会话/上次扫描、空间占用甜甜圈、磁盘、最近操作。
/// Sprint 7：首次运行（`ui.onboarded` 未置位）弹一次三步引导。
class DashboardPage extends ConsumerStatefulWidget {
  const DashboardPage({super.key});

  @override
  ConsumerState<DashboardPage> createState() => _DashboardPageState();
}

class _DashboardPageState extends ConsumerState<DashboardPage> {
  /// 引导只判定一次（invalidate 后 settingsMap 重新加载也不二次弹窗）。
  bool _onboardingChecked = false;

  void _maybeOnboard(AsyncValue<Map<String, String>> settings) {
    if (_onboardingChecked || settings.isLoading) return;
    _onboardingChecked = true;
    if ((settings.value ?? const {})[SettingKeys.uiOnboarded] == 'true') return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _showOnboarding();
    });
  }

  Future<void> _showOnboarding() async {
    await showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (ctx) => AlertDialog(
        key: const Key('onboarding-dialog'),
        title: const Text('欢迎使用 SpacePilot AI'),
        content: const Text(
          '1. 扫描：建立磁盘文件树，看清空间都去了哪。\n'
          '2. 分析：本地引擎找出重复文件、大文件、应用缓存；'
          '云端 AI 可选增强，不联网也一切正常。\n'
          '3. 清理：确认后才动手——移入隔离区（随时可恢复）'
          '或系统回收站。AI 永远没有直接删除你文件的权限。',
        ),
        actions: [
          FilledButton(
            key: const Key('onboarding-close'),
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('知道了'),
          ),
        ],
      ),
    );
    if (!mounted) return;
    try {
      await ref.read(settingsRepositoryProvider).setSetting(
        dbPath: defaultDbPath(),
        key: SettingKeys.uiOnboarded,
        value: 'true',
      );
      ref.invalidate(settingsMapProvider);
    } catch (_) {
      // 写失败就算了：下次启动再弹一次引导，无伤大雅。
    }
  }

  @override
  Widget build(BuildContext context) {
    final settings = ref.watch(settingsMapProvider);
    _maybeOnboard(settings);
    final disks = ref.watch(diskInfosProvider);
    final session = ref.watch(sessionControllerProvider);
    final latest = ref.watch(latestTaskProvider);
    final taskId = ref.watch(currentTaskIdProvider);
    final ops = ref.watch(cleanupOpsProvider);
    final scheme = Theme.of(context).colorScheme;

    return Scaffold(
      appBar: AppBar(title: const Text('SpacePilot AI')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            key: const Key('dashboard-session-card'),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('空间概览', style: Theme.of(context).textTheme.titleMedium),
                  const SizedBox(height: 8),
                  if (session.hasAnalysis)
                    Text(
                      '本次分析完成：候选 ${session.summary!.candidatesTotal.toInt()} 项 · '
                      '约可释放 ${formatBytes(session.summary!.candidatesBytes.toInt())}',
                    )
                  else if (session.taskId != null)
                    Text('扫描完成，尚未运行文件分析。',
                        style: TextStyle(color: scheme.onSurfaceVariant))
                  else if (latest.isLoading)
                    const Text('正在读取上次扫描…')
                  else if (latest.value != null)
                    Text(
                      '上次扫描：${latest.value!.filesScanned.toInt()} 个文件 · '
                      '${formatBytes(latest.value!.bytesScanned.toInt())}'
                      '${latest.value!.completedAt != null ? ' · ${formatDateTime(latest.value!.completedAt!)}' : ''}',
                    )
                  else
                    Text('还没有扫描记录，先跑一次扫描吧。',
                        style: TextStyle(color: scheme.onSurfaceVariant)),
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 8,
                    children: [
                      FilledButton.icon(
                        key: const Key('dashboard-cta-scan'),
                        icon: const Icon(Icons.play_arrow),
                        label: const Text('开始扫描'),
                        onPressed: () => context.go('/scan'),
                      ),
                      if (taskId != null)
                        OutlinedButton(
                          key: const Key('dashboard-open-results'),
                          onPressed: () {
                            if (session.taskId == null) {
                              ref
                                  .read(sessionControllerProvider.notifier)
                                  .setTask(taskId);
                            }
                            context.go('/results');
                          },
                          child: const Text('查看结果'),
                        ),
                    ],
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 16),
          if (taskId != null)
            Card(
              key: const Key('dashboard-donut'),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('空间占用分类',
                        style: Theme.of(context).textTheme.titleSmall),
                    const SizedBox(height: 8),
                    _DonutSlot(taskId: taskId),
                  ],
                ),
              ),
            ),
          const SizedBox(height: 16),
          Text('磁盘', style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 8),
          disks.when(
            loading: () => const Padding(
              padding: EdgeInsets.all(24),
              child: Center(child: CircularProgressIndicator()),
            ),
            error: (e, _) => Text('读取磁盘信息失败：$e',
                style: TextStyle(color: scheme.error)),
            data: (list) => list.isEmpty
                ? Text('未发现已挂载的磁盘',
                    style: TextStyle(color: scheme.onSurfaceVariant))
                : Column(
                    children: [
                      for (final d in list)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 12),
                          child: DiskCard(info: d),
                        ),
                    ],
                  ),
          ),
          const SizedBox(height: 8),
          Card(
            key: const Key('dashboard-recent-ops'),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('最近清理操作',
                      style: Theme.of(context).textTheme.titleSmall),
                  const SizedBox(height: 8),
                  ...ops.when(
                    loading: () => [const Text('读取中…')],
                    error: (e, _) => [
                      Text('读取操作日志失败',
                          style: TextStyle(color: scheme.error)),
                    ],
                    data: (rows) => rows.isEmpty
                        ? [
                            Text('暂无清理记录',
                                style: TextStyle(
                                    color: scheme.onSurfaceVariant)),
                          ]
                        : [
                            for (final op in rows.take(3))
                              Padding(
                                padding: const EdgeInsets.symmetric(
                                    vertical: 2),
                                child: Text(
                                  '${op.completedAt != null ? formatDateTime(op.completedAt!) : '—'} · '
                                  '${operationStatusLabel(op.status)} · '
                                  '释放 ${formatBytes(op.actualBytes.toInt())}',
                                ),
                              ),
                          ],
                  ),
                  Align(
                    alignment: Alignment.centerRight,
                    child: TextButton(
                      onPressed: () => context.go('/cleanup'),
                      child: const Text('清理中心'),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// 甜甜圈取数槽（独立小组件便于按任务 watch）。
class _DonutSlot extends ConsumerWidget {
  const _DonutSlot({required this.taskId});

  final String taskId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final stats = ref.watch(categoryStatsProvider(taskId));
    return stats.when(
      loading: () => const SizedBox(
        height: 80,
        child: Center(child: CircularProgressIndicator()),
      ),
      error: (e, _) => Text('读取分类统计失败',
          style: TextStyle(color: Theme.of(context).colorScheme.error)),
      data: (rows) => CategoryDonut(stats: rows),
    );
  }
}
