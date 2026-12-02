import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

void main() {
  testWidgets('quarantined items listed with totals and dir', (tester) async {
    await pumpApp(tester, location: '/quarantine');
    await tester.pumpAndSettle();

    expect(find.textContaining('blob.bin · 512 B'), findsOneWidget);
    expect(find.textContaining('/home/test/.cache/blob.bin'), findsOneWidget);
    expect(find.textContaining('隔离中 1 项'), findsOneWidget);
    expect(find.byKey(const Key('q-restore-q1')), findsOneWidget);
    expect(find.byKey(const Key('q-purge-q1')), findsOneWidget);
  });

  testWidgets('restore calls repository and refreshes list', (tester) async {
    final fakes = await pumpApp(tester, location: '/quarantine');
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('q-restore-q1')));
    await tester.pumpAndSettle();

    expect(fakes.cleanup.quarantine.single.status, 'restored');
    expect(find.textContaining('已恢复到原位置'), findsOneWidget);
    // 「隔离中」过滤下列表变空。
    expect(find.byKey(const Key('q-restore-q1')), findsNothing);
    expect(find.text('这里空空如也'), findsOneWidget);
  });

  testWidgets('purge asks for confirmation first', (tester) async {
    final fakes = await pumpApp(tester, location: '/quarantine');
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('q-purge-q1')));
    await tester.pumpAndSettle();
    expect(find.text('彻底删除'), findsOneWidget);

    // 取消 → 不动。
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(fakes.cleanup.quarantine.single.status, 'quarantined');

    // 确认 → purged。
    await tester.tap(find.byKey(const Key('q-purge-q1')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('q-purge-confirm')));
    await tester.pumpAndSettle();
    expect(fakes.cleanup.quarantine.single.status, 'purged');
  });

  testWidgets('filter chips switch status view', (tester) async {
    await pumpApp(tester, location: '/quarantine');
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('q-filter-restored')));
    await tester.pumpAndSettle();
    expect(find.text('这里空空如也'), findsOneWidget);

    await tester.tap(find.byKey(const Key('q-filter-all')));
    await tester.pumpAndSettle();
    expect(find.textContaining('blob.bin · 512 B'), findsOneWidget);
  });
}
