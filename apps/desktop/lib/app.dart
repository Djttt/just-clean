import 'package:material_ui/material_ui.dart';
import 'package:go_router/go_router.dart';

import 'app_router.dart';

/// SpacePilot AI — 应用外壳（GoRouter + material_ui，Claude.md §6.3）。
class SpacePilotApp extends StatefulWidget {
  const SpacePilotApp({super.key, this.initialLocation = '/'});

  /// 测试可用非首页路由启动。
  final String initialLocation;

  @override
  State<SpacePilotApp> createState() => _SpacePilotAppState();
}

class _SpacePilotAppState extends State<SpacePilotApp> {
  late final GoRouter _router = buildAppRouter(
    initialLocation: widget.initialLocation,
  );

  @override
  void dispose() {
    _router.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp.router(
      title: 'SpacePilot AI',
      theme: ThemeData(
        colorSchemeSeed: const Color(0xFF4F6BED),
        useMaterial3: true,
      ),
      routerConfig: _router,
    );
  }
}
