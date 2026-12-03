import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/features/scan/scan_controller.dart';

import 'package:spacepilot_desktop/src/rust/api.dart';

import 'test_fakes.dart';

void main() {
  testWidgets('idle UI: root field prefilled, start button ready', (
    tester,
  ) async {
    await pumpApp(tester, location: '/scan');
    expect(find.text('未开始'), findsOneWidget);
    expect(find.text('开始扫描'), findsOneWidget);
    final field = tester.widget<TextField>(
      find.byKey(const Key('scan-root-field')),
    );
    expect(field.controller!.text, isNotEmpty);
  });

  testWidgets('start → polls → completes and stops polling', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan', scanScript: [
      snap('running', files: 100, dirs: 5, bytes: 2048, currentPath: '/home/test/x'),
      snap('completed', files: 4200, dirs: 90, bytes: 1 << 30),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump(); // startScan + 第一次轮询 → running

    expect(find.text('扫描中'), findsOneWidget);
    expect(find.textContaining('正在扫描：/home/test/x'), findsOneWidget);
    expect(find.byKey(const Key('scan-progress')), findsOneWidget);

    await tester.pump(ScanController.pollInterval);
    await tester.pump(); // 定时器触发 → completed

    expect(find.text('已完成'), findsOneWidget);
    expect(find.textContaining('共 4200 个文件'), findsOneWidget);
    expect(find.textContaining('1.0 GiB'), findsOneWidget);
    expect(find.byKey(const Key('scan-analyze-button')), findsOneWidget);

    final pollsAtTerminal = fakes.scan.pollCount;
    await tester.pump(const Duration(seconds: 2));
    expect(fakes.scan.pollCount, pollsAtTerminal, reason: '终态后应停止轮询');
  });

  testWidgets('pause → resume drives repository and UI', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan', scanScript: [
      snap('running', files: 1),
      snap('paused', files: 2),
      snap('completed', files: 9),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    expect(find.text('扫描中'), findsOneWidget);

    await tester.tap(find.byKey(const Key('scan-pause-button')));
    await tester.pump();
    expect(fakes.scan.lastPaused, 'task-1');
    expect(find.text('已暂停'), findsOneWidget);
    expect(find.byKey(const Key('scan-resume-button')), findsOneWidget);

    await tester.tap(find.byKey(const Key('scan-resume-button')));
    await tester.pump();
    expect(fakes.scan.lastResumed, 'task-1');

    await tester.pump(ScanController.pollInterval);
    await tester.pump();
    expect(find.text('已完成'), findsOneWidget);
    expect(find.textContaining('共 9 个文件'), findsOneWidget);
  });

  testWidgets('cancel stops a running scan', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan', scanScript: [
      snap('running', files: 3),
      snap('cancelled', files: 5),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('scan-cancel-button')));
    await tester.pump();

    expect(fakes.scan.lastCancelled, 'task-1');
    expect(find.text('已取消'), findsOneWidget);
  });

  testWidgets('start failure surfaces an error message', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan');
    fakes.scan.failOnStart = true;
    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    expect(find.textContaining('启动扫描失败'), findsOneWidget);
  });

  testWidgets('completed → 分析并查看结果 → 进入结果页并展示汇总', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan', scanScript: [
      snap('completed', files: 10, bytes: 5000),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    await tester.pump(ScanController.pollInterval);
    await tester.pump();

    await tester.tap(find.byKey(const Key('scan-analyze-button')));
    await tester.pumpAndSettle();

    expect(fakes.analysis.runCount, 1);
    // 已跳到结果页，且分析汇总卡可见。
    expect(find.text('扫描结果'), findsOneWidget);
    expect(find.textContaining('哈希 3 个'), findsOneWidget);
    expect(find.textContaining('清理候选 3 项'), findsOneWidget);
  });

  testWidgets('probe button reports permissions', (tester) async {
    final fakes = await pumpApp(tester, location: '/scan');
    await tester.tap(find.byKey(const Key('scan-probe-button')));
    await tester.pumpAndSettle();
    expect(fakes.scan.probeCount, 1);
    expect(find.textContaining('权限检测：可读可写'), findsOneWidget);

    // 不可读目录 → 红色提示文案。
    fakes.scan.probe = const ApiProbeResult(
      path: '/nope',
      exists: false,
      isDir: false,
      readable: false,
      writable: false,
      message: '目录不可访问：No such file or directory (os error 2)',
    );
    await tester.tap(find.byKey(const Key('scan-probe-button')));
    await tester.pumpAndSettle();
    expect(find.textContaining('权限检测：目录不可访问'), findsOneWidget);
    expect(find.textContaining('目录不存在'), findsOneWidget);
  });

  testWidgets('analysis failure stays on scan page with error', (tester) async {
    await pumpApp(
      tester,
      location: '/scan',
      failAnalysis: true,
      scanScript: [snap('completed', files: 10)],
    );

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    await tester.pump(ScanController.pollInterval);
    await tester.pump();

    await tester.tap(find.byKey(const Key('scan-analyze-button')));
    await tester.pumpAndSettle();

    expect(find.textContaining('分析失败'), findsOneWidget);
    // 仍在扫描页（未跳转）。
    expect(find.byKey(const Key('scan-analyze-button')), findsOneWidget);
  });
}
