import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/data/analysis_api.dart';
import 'package:spacepilot_desktop/data/cleanup_api.dart';
import 'package:spacepilot_desktop/data/scan_api.dart' show ScanRepository;
import 'package:spacepilot_desktop/features/analysis/analysis_controller.dart';
import 'package:spacepilot_desktop/features/cleanup/cleanup_controller.dart';
import 'package:spacepilot_desktop/features/scan/scan_controller.dart'
    show ScanController, scanRepositoryProvider;
import 'package:spacepilot_desktop/features/scan/scan_page.dart';
import 'package:spacepilot_desktop/src/rust/api.dart';

class _DoneScanRepository implements ScanRepository {
  @override
  Future<String> startScan({
    required String dbPath,
    required List<String> roots,
  }) async => 'task-1';

  @override
  Future<ApiScanSnapshot?> getSnapshot(String taskId) async => ApiScanSnapshot(
    taskId: 'task-1',
    roots: const ['/home/test'],
    status: 'completed',
    filesScanned: BigInt.from(10),
    dirsScanned: BigInt.from(2),
    bytesScanned: BigInt.from(5000),
    errorsCount: BigInt.zero,
    currentPath: null,
  );

  @override
  Future<void> pauseScan(String taskId) async {}
  @override
  Future<void> resumeScan(String taskId) async {}
  @override
  Future<void> cancelScan(String taskId) async {}
}

class _FakeAnalysisRepository implements AnalysisRepository {
  const _FakeAnalysisRepository();

  @override
  Future<ApiAnalysisSummary> runAnalysis({
    required String dbPath,
    required String taskId,
  }) async => const ApiAnalysisSummary(
    filesHashed: 3,
    hashesReused: 0,
    hashErrors: 0,
    duplicateGroups: 0,
    duplicateCopies: 0,
    wastedBytes: 0,
    ruleCandidates: 3,
    duplicateCandidates: 0,
    largeCandidates: 0,
    candidatesTotal: 3,
    candidatesBytes: 3072,
  );

  ApiCleanupCandidate _cand(String id, String name) => ApiCleanupCandidate(
    id: id,
    fileEntryId: 'fe-$id',
    path: '/home/test/.cache/$name',
    name: name,
    fileType: 'file',
    category: 'application_cache',
    riskLevel: 'low',
    estimatedBytes: 1024,
    recommendation: 'review_and_clean',
    reason: '命中内置规则',
  );

  @override
  Future<List<ApiFileRow>> getLargeFiles({
    required String dbPath,
    required String taskId,
    int limit = 100,
    String sortBy = 'size_desc',
  }) async => const [];

  @override
  Future<List<ApiCategoryStat>> getCategoryStats({
    required String dbPath,
    required String taskId,
  }) async => const [];

  @override
  Future<List<ApiDuplicateGroup>> getDuplicateGroups({
    required String dbPath,
    required String taskId,
    int limit = 50,
  }) async => const [];

  @override
  Future<List<ApiCleanupCandidate>> getCandidates({
    required String dbPath,
    required String taskId,
    String? category,
    int limit = 200,
  }) async => [
    _cand('c1', 'one.bin'),
    _cand('c2', 'two.bin'),
    _cand('c3', 'three.bin'),
  ];
}

class _FakeCleanupRepository implements CleanupRepository {
  _FakeCleanupRepository();

  final List<ApiQuarantineItem> quarantine = [];
  int previewCount = 0;
  int executeCount = 0;
  final List<String> restored = [];
  final List<String> purged = [];

  @override
  Future<ApiCleanupPreview> previewCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
  }) async {
    previewCount++;
    final items = [
      for (final id in candidateIds)
        ApiCleanupPreviewItem(
          candidateId: id,
          path: '/home/test/.cache/$id',
          name: '$id.bin',
          riskLevel: 'low',
          estimatedBytes: 1024,
          include: id != 'c3',
          rejectReason: id == 'c3' ? '位于禁止清理目录 /usr/' : null,
        ),
    ];
    final included = items.where((i) => i.include).length;
    return ApiCleanupPreview(
      items: items,
      includedCount: included,
      rejectedCount: items.length - included,
      estimatedBytes: included * 1024,
    );
  }

  @override
  Future<ApiCleanupExecution> executeCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
    required String quarantineDir,
    required bool confirm,
  }) async {
    executeCount++;
    final included = candidateIds.where((i) => i != 'c3').toList();
    for (final id in included) {
      quarantine.add(
        ApiQuarantineItem(
          id: 'q-$id',
          operationId: 'op-1',
          originalPath: '/home/test/.cache/$id.bin',
          quarantinePath: '/q/q-${id}__$id.bin',
          fileSize: 1024,
          fileHash: 'x',
          status: 'quarantined',
          quarantinedAt: 1,
          restoredAt: null,
        ),
      );
    }
    return ApiCleanupExecution(
      planId: 'p-1',
      operationId: 'op-1',
      status: 'completed',
      quarantinedCount: included.length,
      failedCount: 0,
      actualBytes: included.length * 1024,
      failures: const [],
    );
  }

  @override
  Future<List<ApiQuarantineItem>> listQuarantine({
    required String dbPath,
    String? status,
    int limit = 100,
  }) async => List.of(quarantine);

  @override
  Future<ApiQuarantineItem> restoreQuarantine({
    required String dbPath,
    required String itemId,
  }) async {
    restored.add(itemId);
    final i = quarantine.indexWhere((q) => q.id == itemId);
    quarantine[i] = ApiQuarantineItem(
      id: itemId,
      operationId: quarantine[i].operationId,
      originalPath: quarantine[i].originalPath,
      quarantinePath: quarantine[i].quarantinePath,
      fileSize: quarantine[i].fileSize,
      fileHash: quarantine[i].fileHash,
      status: 'restored',
      quarantinedAt: quarantine[i].quarantinedAt,
      restoredAt: 2,
    );
    return quarantine[i];
  }

  @override
  Future<ApiQuarantineItem> purgeQuarantine({
    required String dbPath,
    required String itemId,
  }) async {
    purged.add(itemId);
    final i = quarantine.indexWhere((q) => q.id == itemId);
    quarantine[i] = ApiQuarantineItem(
      id: itemId,
      operationId: quarantine[i].operationId,
      originalPath: quarantine[i].originalPath,
      quarantinePath: quarantine[i].quarantinePath,
      fileSize: quarantine[i].fileSize,
      fileHash: quarantine[i].fileHash,
      status: 'purged',
      quarantinedAt: quarantine[i].quarantinedAt,
      restoredAt: null,
    );
    return quarantine[i];
  }
}

Future<(_FakeCleanupRepository, WidgetTester)> pumpReady(
  WidgetTester tester,
) async {
  final cleanup = _FakeCleanupRepository();
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        scanRepositoryProvider.overrideWithValue(_DoneScanRepository()),
        analysisRepositoryProvider.overrideWithValue(
          const _FakeAnalysisRepository(),
        ),
        cleanupRepositoryProvider.overrideWithValue(cleanup),
      ],
      child: const MaterialApp(home: ScanPage()),
    ),
  );
  await tester.tap(find.byKey(const Key('scan-start-button')));
  await tester.pump();
  await tester.pump(ScanController.pollInterval);
  await tester.pump();
  // 跑一次分析让候选出现（清理面板由候选驱动）。
  await tester.tap(find.byKey(const Key('analysis-run-button')));
  await tester.pump();
  await tester.pump();
  return (cleanup, tester);
}

/// 屏幕外控件（SingleChildScrollView）先滚动到可见再点。
Future<void> tapK(WidgetTester t, Key k) async {
  await t.ensureVisible(find.byKey(k));
  await t.tap(find.byKey(k));
}

void main() {
  testWidgets('select → confirm dialog → quarantine flow', (tester) async {
    final (cleanup, _) = await pumpReady(tester);

    // 面板出现，3 个候选。
    expect(find.text('安全清理'), findsOneWidget);
    expect(find.byKey(const Key('cleanup-check-c1')), findsOneWidget);
    expect(find.byKey(const Key('cleanup-check-c3')), findsOneWidget);
    expect(find.text('清理 0 项'), findsOneWidget);

    await tapK(tester, const Key('cleanup-check-c1'));
    await tapK(tester, const Key('cleanup-check-c2'));
    await tapK(tester, const Key('cleanup-check-c3'));
    await tester.pump();
    expect(find.text('清理 3 项'), findsOneWidget);

    await tapK(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle();
    expect(cleanup.previewCount, 1);
    // 确认弹窗 + 被过滤项提示。
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(find.textContaining('2 个文件移入隔离区'), findsOneWidget);
    expect(find.textContaining('跳过 c3.bin'), findsOneWidget);

    await tester.tap(find.byKey(const Key('cleanup-confirm-button')));
    await tester.pumpAndSettle();
    expect(cleanup.executeCount, 1);
    expect(find.textContaining('已隔离 2 个文件'), findsOneWidget);
    expect(find.textContaining('隔离区（2）'), findsOneWidget);
    expect(find.byKey(const Key('cleanup-restore-q-c1')), findsOneWidget);
  });

  testWidgets('cancel in dialog does not execute', (tester) async {
    final (cleanup, _) = await pumpReady(tester);

    await tapK(tester, const Key('cleanup-check-c1'));
    await tester.pump();
    await tapK(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();

    expect(cleanup.previewCount, 1);
    expect(cleanup.executeCount, 0);
  });

  testWidgets('restore and purge act on quarantine list', (tester) async {
    final (cleanup, _) = await pumpReady(tester);

    await tapK(tester, const Key('cleanup-check-c1'));
    await tapK(tester, const Key('cleanup-check-c2'));
    await tester.pump();
    await tapK(tester, const Key('cleanup-run-button'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('cleanup-confirm-button')));
    await tester.pumpAndSettle();
    expect(find.textContaining('隔离区（2）'), findsOneWidget);

    await tapK(tester, const Key('cleanup-restore-q-c1'));
    await tester.pumpAndSettle();
    expect(cleanup.restored, ['q-c1']);
    expect(find.textContaining('隔离区（1）'), findsOneWidget);

    await tapK(tester, const Key('cleanup-purge-q-c2'));
    await tester.pumpAndSettle();
    expect(cleanup.purged, ['q-c2']);
    expect(find.textContaining('隔离区（0）'), findsOneWidget);
    expect(find.text('空空如也'), findsOneWidget);
  });
}
