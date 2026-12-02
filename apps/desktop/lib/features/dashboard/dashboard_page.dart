import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../scan/scan_page.dart';
import 'providers.dart';
import 'widgets/disk_card.dart';

/// F01 磁盘空间分析 — 首页磁盘概览。
class DashboardPage extends ConsumerWidget {
  const DashboardPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final disks = ref.watch(diskInfosProvider);
    return Scaffold(
      appBar: AppBar(
        title: const Text('SpacePilot AI'),
        actions: [
          IconButton(
            key: const Key('goto-scan-button'),
            icon: const Icon(Icons.play_circle_outline),
            tooltip: '磁盘扫描',
            onPressed: () =>
                Navigator.of(context)
                    .push(MaterialPageRoute(builder: (_) => const ScanPage())),
          ),
          Padding(
            padding: const EdgeInsets.only(right: 16),
            child: Center(
              child: Text(
                '磁盘概览',
                style: Theme.of(context).textTheme.titleSmall,
              ),
            ),
          ),
        ],
      ),
      body: disks.when(
        loading: () => const Center(
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              CircularProgressIndicator(),
              SizedBox(height: 8),
              Text('正在读取磁盘信息…'),
            ],
          ),
        ),
        error: (e, _) => Center(child: Text('读取磁盘信息失败：$e')),
        data: (list) => list.isEmpty
            ? const Center(child: Text('未发现已挂载的磁盘'))
            : ListView.separated(
                padding: const EdgeInsets.all(16),
                itemCount: list.length,
                separatorBuilder: (_, _) => const SizedBox(height: 12),
                itemBuilder: (context, i) => DiskCard(info: list[i]),
              ),
      ),
    );
  }
}
