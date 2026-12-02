import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/data/scan_api.dart';
import 'package:spacepilot_desktop/features/scan/scan_controller.dart';
import 'package:spacepilot_desktop/features/scan/scan_page.dart';
import 'package:spacepilot_desktop/src/rust/api.dart';

/// 不加载原生库的 fake；getSnapshot 按脚本顺序返回（模拟 Rust 侧状态推进）。
class FakeScanRepository implements ScanRepository {
  FakeScanRepository(this.script);

  final List<ApiScanSnapshot> script;
  int pollCount = 0;
  String? lastPaused;
  String? lastResumed;
  String? lastCancelled;
  bool failOnStart = false;

  @override
  Future<String> startScan({
    required String dbPath,
    required List<String> roots,
  }) async {
    if (failOnStart) throw Exception('boom');
    return 'task-1';
  }

  @override
  Future<ApiScanSnapshot?> getSnapshot(String taskId) async {
    final snap = script[pollCount.clamp(0, script.length - 1)];
    pollCount++;
    return snap;
  }

  @override
  Future<void> pauseScan(String taskId) async => lastPaused = taskId;

  @override
  Future<void> resumeScan(String taskId) async => lastResumed = taskId;

  @override
  Future<void> cancelScan(String taskId) async => lastCancelled = taskId;
}

ApiScanSnapshot _snap(
  String status, {
  int files = 0,
  int dirs = 0,
  int bytes = 0,
  int errors = 0,
  String? currentPath,
}) => ApiScanSnapshot(
  taskId: 'task-1',
  roots: const ['/home/test'],
  status: status,
  filesScanned: BigInt.from(files),
  dirsScanned: BigInt.from(dirs),
  bytesScanned: BigInt.from(bytes),
  errorsCount: BigInt.from(errors),
  currentPath: currentPath,
);

void main() {
  Future<FakeScanRepository> pumpPage(
    WidgetTester tester,
    List<ApiScanSnapshot> script, {
    bool failOnStart = false,
  }) async {
    final repo = FakeScanRepository(script)..failOnStart = failOnStart;
    await tester.pumpWidget(
      ProviderScope(
        overrides: [scanRepositoryProvider.overrideWithValue(repo)],
        child: const MaterialApp(home: ScanPage()),
      ),
    );
    return repo;
  }

  testWidgets('idle UI: root field prefilled, start button ready', (
    tester,
  ) async {
    await pumpPage(tester, [_snap('completed')]);
    expect(find.text('未开始'), findsOneWidget);
    expect(find.text('开始扫描'), findsOneWidget);
    // 默认填入用户主目录（非空）。
    final field = tester.widget<TextField>(
      find.byKey(const Key('scan-root-field')),
    );
    expect(field.controller!.text, isNotEmpty);
  });

  testWidgets('start → polls → completes and stops polling', (tester) async {
    final repo = await pumpPage(tester, [
      _snap(
        'running',
        files: 100,
        dirs: 5,
        bytes: 2048,
        currentPath: '/home/test/x',
      ),
      _snap('completed', files: 4200, dirs: 90, bytes: 1 << 30),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump(); // startScan + 第一次轮询 → running

    expect(find.text('扫描中'), findsOneWidget);
    expect(find.textContaining('正在扫描：/home/test/x'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);

    await tester.pump(ScanController.pollInterval);
    await tester.pump(); // 定时器触发 → completed

    expect(find.text('已完成'), findsOneWidget);
    expect(find.textContaining('共 4200 个文件'), findsOneWidget);
    expect(find.textContaining('1.0 GiB'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsNothing);

    final pollsAtTerminal = repo.pollCount;
    await tester.pump(const Duration(seconds: 2));
    expect(repo.pollCount, pollsAtTerminal, reason: '终态后应停止轮询');
  });

  testWidgets('pause → resume drives repository and UI', (tester) async {
    final repo = await pumpPage(tester, [
      _snap('running', files: 1),
      _snap('paused', files: 2),
      _snap('completed', files: 9),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    expect(find.text('扫描中'), findsOneWidget);

    await tester.tap(find.byKey(const Key('scan-pause-button')));
    await tester.pump();
    expect(repo.lastPaused, 'task-1');
    expect(find.text('已暂停'), findsOneWidget);
    expect(find.byKey(const Key('scan-resume-button')), findsOneWidget);

    await tester.tap(find.byKey(const Key('scan-resume-button')));
    await tester.pump();
    expect(repo.lastResumed, 'task-1');

    await tester.pump(ScanController.pollInterval);
    await tester.pump();
    expect(find.text('已完成'), findsOneWidget);
    expect(find.textContaining('共 9 个文件'), findsOneWidget);
  });

  testWidgets('cancel stops a running scan', (tester) async {
    final repo = await pumpPage(tester, [
      _snap('running', files: 3),
      _snap('cancelled', files: 5),
    ]);

    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('scan-cancel-button')));
    await tester.pump();

    expect(repo.lastCancelled, 'task-1');
    expect(find.text('已取消'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsNothing);
  });

  testWidgets('start failure surfaces an error message', (tester) async {
    await pumpPage(tester, [_snap('completed')], failOnStart: true);
    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump();
    expect(find.textContaining('启动扫描失败'), findsOneWidget);
  });
}
