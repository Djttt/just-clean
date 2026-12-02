import 'package:material_ui/material_ui.dart';

/// 「标题 + 灰色路径 + 右侧数值」的紧凑列表行（各文件列表共用）。
class FileRow extends StatelessWidget {
  const FileRow({
    super.key,
    required this.title,
    required this.subtitle,
    this.trailing = '',
    this.trailingWidget,
  });

  final String title;
  final String subtitle;
  final String trailing;
  final Widget? trailingWidget;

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
                  style: Theme.of(
                    context,
                  ).textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ],
            ),
          ),
          trailingWidget ??
              (trailing.isNotEmpty
                  ? Padding(
                      padding: const EdgeInsets.only(left: 8),
                      child: Text(trailing),
                    )
                  : const SizedBox.shrink()),
        ],
      ),
    );
  }
}
