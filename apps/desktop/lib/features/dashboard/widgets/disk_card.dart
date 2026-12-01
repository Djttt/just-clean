import 'package:material_ui/material_ui.dart';

import '../../../shared/utils/format.dart';
import '../../../src/rust/api.dart';

/// 单个磁盘的容量卡片：挂载点、文件系统、使用率条、剩余空间。
class DiskCard extends StatelessWidget {
  const DiskCard({super.key, required this.info});

  final ApiDiskInfo info;

  @override
  Widget build(BuildContext context) {
    final total = info.totalBytes.toDouble();
    final fraction = total > 0 ? info.usedBytes.toDouble() / total : 0.0;
    final title = info.volumeName ?? info.mountPoint;
    final theme = Theme.of(context);

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                const Icon(Icons.storage),
                const SizedBox(width: 8),
                Expanded(
                  child:
                      Text(title, style: theme.textTheme.titleMedium),
                ),
                Text('${formatFraction(fraction)} 已用'),
              ],
            ),
            const SizedBox(height: 8),
            ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: LinearProgressIndicator(value: fraction, minHeight: 8),
            ),
            const SizedBox(height: 8),
            Text(
              '${info.mountPoint} · ${info.filesystem} · '
              '已用 ${formatBytes(info.usedBytes.toInt())} / ${formatBytes(info.totalBytes.toInt())}，'
              '剩余 ${formatBytes(info.availableBytes.toInt())}',
              style: theme.textTheme.bodySmall,
            ),
          ],
        ),
      ),
    );
  }
}
