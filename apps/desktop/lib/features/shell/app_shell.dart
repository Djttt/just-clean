import 'package:material_ui/material_ui.dart';
import 'package:go_router/go_router.dart';

/// 桌面端应用外壳：左侧 NavigationRail + 右侧页面（Sprint 4）。
class AppShell extends StatelessWidget {
  const AppShell({super.key, required this.child});

  final Widget child;

  static const List<(IconData, String, String)> destinations = [
    (Icons.dashboard_outlined, '首页', '/'),
    (Icons.play_circle_outlined, '扫描', '/scan'),
    (Icons.insights_outlined, '结果', '/results'),
    (Icons.folder_outlined, '大文件', '/large-files'),
    (Icons.copy_all_outlined, '重复文件', '/duplicates'),
    (Icons.auto_fix_high, '清理中心', '/cleanup'),
    (Icons.inventory_2_outlined, '隔离区', '/quarantine'),
    (Icons.settings_outlined, '设置', '/settings'),
  ];

  static int selectedIndexFor(String path) {
    if (path == '/') return 0;
    final i = destinations.indexWhere(
      (d) => d.$3 != '/' && (path == d.$3 || path.startsWith('${d.$3}/')),
    );
    return i < 0 ? 0 : i;
  }

  @override
  Widget build(BuildContext context) {
    final location = GoRouterState.of(context).uri.path;
    final index = selectedIndexFor(location);
    return Scaffold(
      body: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          NavigationRail(
            key: const Key('app-nav-rail'),
            selectedIndex: index,
            labelType: NavigationRailLabelType.all,
            onDestinationSelected: (i) => context.go(destinations[i].$3),
            destinations: [
              for (final d in destinations)
                NavigationRailDestination(
                  icon: Icon(d.$1),
                  label: Text(d.$2),
                ),
            ],
          ),
          const VerticalDivider(width: 1),
          Expanded(child: child),
        ],
      ),
    );
  }
}
