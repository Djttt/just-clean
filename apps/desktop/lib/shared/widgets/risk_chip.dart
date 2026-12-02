import 'package:material_ui/material_ui.dart';

import '../utils/labels.dart';

/// 风险等级小芯片：安全=绿、低=浅绿、中=琥珀、高/禁止=红。
class RiskChip extends StatelessWidget {
  const RiskChip({super.key, required this.risk});

  final String risk;

  Color _color(ColorScheme scheme) => switch (risk) {
    'safe' => const Color(0xFF1B7F3B),
    'low' => const Color(0xFF4C8D3F),
    'medium' => const Color(0xFFB26A00),
    'high' => const Color(0xFFC0392B),
    'blocked' => const Color(0xFF8E1F14),
    _ => scheme.onSurfaceVariant,
  };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = _color(scheme);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: color.withValues(alpha: 0.4)),
      ),
      child: Text(
        riskLabel(risk),
        style: Theme.of(
          context,
        ).textTheme.labelSmall?.copyWith(color: color),
      ),
    );
  }
}
