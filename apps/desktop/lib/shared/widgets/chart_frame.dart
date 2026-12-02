import 'package:material_ui/material_ui.dart';
// ignore: deprecated_member_use — fl_chart 互操作需要真·flutter/material 层
import 'package:flutter/material.dart' as m;

/// 图表外壳：fl_chart 内部使用 flutter/material 的 Tooltip/Theme/Localizations，
/// 而应用主体是 material_ui（flutter/material 的 fork，两套主题类型不同）。
/// 所有 fl_chart 图表都必须包在本组件里，补上 flutter/material 侧的
/// Theme + Localizations 祖先，否则会 assert「No MaterialLocalizations found」。
class ChartFrame extends StatelessWidget {
  const ChartFrame({super.key, required this.height, required this.child});

  static const seed = Color(0xFF4F6BED);

  final double height;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: height,
      child: m.Theme(
        data: m.ThemeData(
          colorScheme: m.ColorScheme.fromSeed(seedColor: seed),
        ),
        child: m.Localizations(
          locale: Localizations.localeOf(context),
          delegates: const [
            m.DefaultMaterialLocalizations.delegate,
            m.DefaultWidgetsLocalizations.delegate,
          ],
          child: child,
        ),
      ),
    );
  }
}
