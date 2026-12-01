import 'package:material_ui/material_ui.dart';

import 'features/dashboard/dashboard_page.dart';

/// SpacePilot AI — 应用外壳（路由后续由 GoRouter 接管，Sprint 4）。
class SpacePilotApp extends StatelessWidget {
  const SpacePilotApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'SpacePilot AI',
      theme: ThemeData(
        colorSchemeSeed: const Color(0xFF4F6BED),
        useMaterial3: true,
      ),
      home: const DashboardPage(),
    );
  }
}
