import 'package:material_ui/material_ui.dart';
import 'package:go_router/go_router.dart';

import 'features/analysis/duplicates_page.dart';
import 'features/analysis/large_files_page.dart';
import 'features/analysis/results_page.dart';
import 'features/cleanup/cleanup_page.dart';
import 'features/cleanup/quarantine_page.dart';
import 'features/dashboard/dashboard_page.dart';
import 'features/scan/scan_page.dart';
import 'features/settings/settings_page.dart';
import 'features/shell/app_shell.dart';

/// 路由表（Claude.md §6.3 GoRouter）。
///
/// 注意：所有 GoRoute 必须用 `pageBuilder` + material_ui 的 MaterialPage；
/// 默认 `builder` 会套 flutter/material 的 MaterialPage，缺 material_ui
/// 主题祖先会 assert。外壳用普通 ShellRoute（StatefulShellRoute 内置
/// flutter/material 的 Scaffold，同样不可用）。
GoRouter buildAppRouter({String initialLocation = '/'}) => GoRouter(
  initialLocation: initialLocation,
  routes: [
    ShellRoute(
      builder: (context, state, child) => AppShell(child: child),
      routes: [
        GoRoute(
          path: '/',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const DashboardPage()),
        ),
        GoRoute(
          path: '/scan',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const ScanPage()),
        ),
        GoRoute(
          path: '/results',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const ResultsPage()),
        ),
        GoRoute(
          path: '/large-files',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const LargeFilesPage()),
        ),
        GoRoute(
          path: '/duplicates',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const DuplicatesPage()),
        ),
        GoRoute(
          path: '/cleanup',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const CleanupPage()),
        ),
        GoRoute(
          path: '/quarantine',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const QuarantinePage()),
        ),
        GoRoute(
          path: '/settings',
          pageBuilder: (_, s) =>
              MaterialPage<void>(key: s.pageKey, child: const SettingsPage()),
        ),
      ],
    ),
  ],
);
