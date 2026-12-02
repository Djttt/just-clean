import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

void main() {
  testWidgets('groups render; non-keep members preselected', (tester) async {
    await pumpApp(tester, location: '/duplicates', latestTask: sampleTask);
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('dup-group-g1')), findsOneWidget);
    expect(find.textContaining('2 × 1.0 KiB · 可释放 1.0 KiB'), findsOneWidget);
    expect(find.textContaining('sha256 deadbeefcafe…'), findsWidgets);

    // 默认勾选非保留副本 f3，保留建议 f2 不勾。
    final checked = tester.widget<CheckboxListTile>(
      find.byKey(const Key('dup-check-f3')),
    );
    expect(checked.value, isTrue);
    final keep = tester.widget<CheckboxListTile>(
      find.byKey(const Key('dup-check-f2')),
    );
    expect(keep.value, isFalse);
    expect(find.text('已选 1 个副本'), findsOneWidget);
  });

  testWidgets('cleanup selected maps to candidate ids and executes', (
    tester,
  ) async {
    final fakes = await pumpApp(
      tester,
      location: '/duplicates',
      latestTask: sampleTask,
    );
    await tester.pumpAndSettle();

    await tapKey(tester, const Key('dup-cleanup-button'));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('cleanup-confirm-button')), findsOneWidget);
    await tester.tap(find.byKey(const Key('cleanup-confirm-button')));
    await tester.pumpAndSettle();

    // f3 → 候选 c1。
    expect(fakes.cleanup.executeCount, 1);
    expect(fakes.cleanup.lastExecuteIds, ['c1']);
    expect(find.textContaining('已将 1 个副本移入隔离区'), findsOneWidget);
  });
}
