import 'package:material_ui/material_ui.dart';

import '../../shared/utils/format.dart';
import '../../src/rust/api.dart' as frb;

/// 「确认清理」弹窗（清理中心 / 重复文件页共用）。返回用户是否确认。
Future<bool> showCleanupConfirmDialog(
  BuildContext context,
  frb.ApiCleanupPreview pv,
) async {
  final rejected = pv.items.where((i) => !i.include).toList();
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: const Text('确认清理'),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            '将 ${pv.includedCount.toInt()} 个文件移入隔离区，'
            '约 ${formatBytes(pv.estimatedBytes.toInt())}。随时可恢复。',
          ),
          if (rejected.isNotEmpty) ...[
            const SizedBox(height: 8),
            for (final r in rejected)
              Text(
                '跳过 ${r.name}：${r.rejectReason ?? ''}',
                style: Theme.of(ctx).textTheme.bodySmall,
              ),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(ctx).pop(false),
          child: const Text('取消'),
        ),
        FilledButton(
          key: const Key('cleanup-confirm-button'),
          onPressed: () => Navigator.of(ctx).pop(true),
          child: const Text('确认清理'),
        ),
      ],
    ),
  );
  return confirmed == true;
}
