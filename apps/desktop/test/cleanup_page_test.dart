import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

void main() {
  Future<AppFakes> pumpCleanup(WidgetTester tester) =>
      pumpApp(tester, location: '/cleanup', latestTask: sampleTask);

  testWidgets('candidates render with risk chips and category filter', (
    tester,
  ) async {
    await pumpCleanup(tester);
    await tester.pumpAndSettle();

    expect(find.textContaining('重复文件 · a.bin'), findsOneWidget);
    expect(find.textContaining('应用缓存 · blob.bin'), findsOneWidget);
    expect(find.text('低风险'), findsOneWidget);
    expect(find.text('安全'), findsOneWidget);
    // 操作日志。
    expect(find.textContaining('完成 · 1.5 KiB'), findsOneWidget);

    // 类别过滤：只看缓存。
    await tapKey(tester, const Key('cleanup-filter-应用缓存'));
    await tester.pumpAndSettle();
    expect(find.textContaining('应用缓存 · blob.bin'), findsOneWidget);
    expect(find.textContaining('重复文件 · a.bin'), findsNothing);
  });

  testWidgets('select → confirm dialog → execute → done card', (tester) async {
    final fakes = await pumpCleanup(tester);
    await tester.pumpAndSettle();

    await tapKey(tester, const Key('cleanup-check-c1'));
    expect(find.text('清理 1 项'), findsOneWidget);

    await tapKey(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle(); // preview → 弹窗

    expect(find.byKey(const Key('cleanup-confirm-button')), findsOneWidget);
    expect(find.textContaining('将 1 个文件移入隔离区'), findsOneWidget);

    await tester.tap(find.byKey(const Key('cleanup-confirm-button')));
    await tester.pumpAndSettle();

    expect(fakes.cleanup.executeCount, 1);
    expect(fakes.cleanup.lastExecuteIds, ['c1']);
    expect(find.byKey(const Key('cleanup-done-card')), findsOneWidget);
    expect(find.textContaining('隔离 1 个文件 · 释放约 1.0 KiB'), findsOneWidget);
  });

  testWidgets('native_trash mode flows through and done card adapts', (
    tester,
  ) async {
    final fakes = await pumpApp(
      tester,
      location: '/cleanup',
      latestTask: sampleTask,
      settings: {'cleanup.mode': 'native_trash'},
    );
    await tester.pumpAndSettle();

    await tapKey(tester, const Key('cleanup-check-c2'));
    await tapKey(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('cleanup-confirm-button')));
    await tester.pumpAndSettle();

    expect(fakes.cleanup.lastMode, 'native_trash');
    expect(find.textContaining('移入系统回收站 1 个文件'), findsOneWidget);
  });

  testWidgets('cancel in dialog does not execute', (tester) async {
    final fakes = await pumpCleanup(tester);
    await tester.pumpAndSettle();

    await tapKey(tester, const Key('cleanup-select-all'));
    await tapKey(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('cleanup-confirm-button')), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();

    expect(fakes.cleanup.executeCount, 0);
    expect(find.byKey(const Key('cleanup-done-card')), findsNothing);
  });
}
