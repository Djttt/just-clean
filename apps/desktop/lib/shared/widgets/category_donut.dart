import 'package:material_ui/material_ui.dart';
import 'package:fl_chart/fl_chart.dart' as fl;

import '../../src/rust/api.dart' as frb;
import '../utils/format.dart';
import '../utils/labels.dart';
import 'chart_frame.dart';

/// 甜甜图配色（按占比降序循环使用）。
const List<Color> _palette = [
  Color(0xFF4F6BED),
  Color(0xFF2E9E6B),
  Color(0xFFE0A62E),
  Color(0xFFD96C47),
  Color(0xFF7A5CD9),
  Color(0xFF3D9BC9),
  Color(0xFFB0486B),
  Color(0xFF6B7280),
];

/// 类别占比甜甜圈 + 图例（首页 / 结果页）。
class CategoryDonut extends StatelessWidget {
  const CategoryDonut({super.key, required this.stats, this.height = 220});

  final List<frb.ApiCategoryStat> stats;
  final double height;

  @override
  Widget build(BuildContext context) {
    final total = stats.fold<int>(0, (sum, s) => sum + s.totalBytes.toInt());
    if (stats.isEmpty || total <= 0) {
      return const SizedBox(
        height: 80,
        child: Center(child: Text('暂无可统计的空间占用')),
      );
    }
    final top = stats.take(7).toList(growable: false);
    final restBytes = stats
        .skip(7)
        .fold<int>(0, (sum, s) => sum + s.totalBytes.toInt());
    final sections = <fl.PieChartSectionData>[];
    final legend = <Widget>[];
    for (var i = 0; i < top.length; i++) {
      final s = top[i];
      final bytes = s.totalBytes.toInt();
      final color = _palette[i % _palette.length];
      sections.add(
        fl.PieChartSectionData(
          value: bytes.toDouble(),
          color: color,
          radius: 34,
          showTitle: false,
        ),
      );
      legend.add(_legendItem(context, color, categoryLabel(s.fileType), bytes, total));
    }
    if (restBytes > 0) {
      sections.add(
        fl.PieChartSectionData(
          value: restBytes.toDouble(),
          color: _palette.last,
          radius: 34,
          showTitle: false,
        ),
      );
      legend.add(_legendItem(context, _palette.last, '其他', restBytes, total));
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        ChartFrame(
          height: height - 72,
          child: fl.PieChart(
            fl.PieChartData(
              sections: sections,
              sectionsSpace: 2,
              centerSpaceRadius: 36,
              startDegreeOffset: -90,
            ),
            duration: Duration.zero,
          ),
        ),
        Wrap(spacing: 12, runSpacing: 4, children: legend),
      ],
    );
  }

  Widget _legendItem(
    BuildContext context,
    Color color,
    String label,
    int bytes,
    int total,
  ) {
    final scheme = Theme.of(context).colorScheme;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(
          width: 10,
          height: 10,
          decoration: BoxDecoration(color: color, shape: BoxShape.circle),
        ),
        const SizedBox(width: 4),
        Text(
          '$label ${formatBytes(bytes)} · ${formatFraction(bytes / total)}',
          style: Theme.of(
            context,
          ).textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
        ),
      ],
    );
  }
}
