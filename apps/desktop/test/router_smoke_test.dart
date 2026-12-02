import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

/// 外壳冒烟：8 条路由都能渲染，导航栏高亮正确。
void main() {
  const routes = <(String, Key)>[
    ('/', Key('dashboard-session-card')),
    ('/scan', Key('scan-root-field')),
    ('/results', Key('results-summary')),
    ('/large-files', Key('lf-minsize-field')),
    ('/duplicates', Key('dup-group-g1')),
    ('/cleanup', Key('cleanup-candidates-card')),
    ('/quarantine', Key('q-filter-all')),
    ('/settings', Key('set-scan-root')),
  ];

  for (final (loc, marker) in routes) {
    testWidgets('renders $loc', (tester) async {
      await pumpApp(tester, location: loc, latestTask: sampleTask);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('app-nav-rail')), findsOneWidget);
      expect(find.byKey(marker), findsOneWidget);
    });
  }

  testWidgets('rail navigates between pages', (tester) async {
    await pumpApp(tester, latestTask: sampleTask);
    await tester.pumpAndSettle();

    final rail = tester.widget<NavigationRail>(
      find.byKey(const Key('app-nav-rail')),
    );
    expect(rail.selectedIndex, 0);

    // 点「隔离区」（index 6）。
    await tester.tap(find.text('隔离区').first);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('q-filter-all')), findsOneWidget);

    final rail2 = tester.widget<NavigationRail>(
      find.byKey(const Key('app-nav-rail')),
    );
    expect(rail2.selectedIndex, 6);
  });
}
