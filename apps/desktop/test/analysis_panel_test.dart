import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/data/analysis_api.dart';
import 'package:spacepilot_desktop/data/scan_api.dart' show ScanRepository;
import 'package:spacepilot_desktop/features/analysis/analysis_controller.dart';
import 'package:spacepilot_desktop/features/scan/scan_controller.dart'
    show ScanController, scanRepositoryProvider;
import 'package:spacepilot_desktop/features/scan/scan_page.dart';
import 'package:spacepilot_desktop/src/rust/api.dart';

/// 扫描立即完成的 fake，让分析面板可见。
class _DoneScanRepository implements ScanRepository {
  @override
  Future<String> startScan({
    required String dbPath,
    required List<String> roots,
  }) async => 'task-1';

  @override
  Future<ApiScanSnapshot?> getSnapshot(String taskId) async =>
      ApiScanSnapshot(
        taskId: 'task-1',
        roots: ['/home/test'],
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

class FakeAnalysisRepository implements AnalysisRepository {
  FakeAnalysisRepository({this.fail = false});

  final bool fail;
  int runCount = 0;

  @override
  Future<ApiAnalysisSummary> runAnalysis({
    required String dbPath,
    required String taskId,
  }) async {
    runCount++;
    if (fail) throw Exception('disk on fire');
    return const ApiAnalysisSummary(
      filesHashed: 3,
      hashesReused: 0,
      hashErrors: 1,
      duplicateGroups: 1,
      duplicateCopies: 1,
      wastedBytes: 2048,
      ruleCandidates: 1,
      duplicateCandidates: 1,
      largeCandidates: 1,
      candidatesTotal: 3,
      candidatesBytes: 5000,
    );
  }

  @override
  Future<List<ApiFileRow>> getLargeFiles({
    required String dbPath,
    required String taskId,
    int limit = 100,
    String sortBy = 'size_desc',
  }) async => const [
    ApiFileRow(
      id: 'f1',
      path: '/home/test/video.mp4',
      name: 'video.mp4',
      fileType: 'video',
      sizeBytes: 3072,
      modifiedAt: null,
    ),
  ];

  @override
  Future<List<ApiCategoryStat>> getCategoryStats({
    required String dbPath,
    required String taskId,
  }) async => const [
    ApiCategoryStat(fileType: 'video', fileCount: 1, totalBytes: 3072),
    ApiCategoryStat(fileType: 'file', fileCount: 9, totalBytes: 1928),
  ];

  @override
  Future<List<ApiDuplicateGroup>> getDuplicateGroups({
    required String dbPath,
    required String taskId,
    int limit = 50,
  }) async => const [
    ApiDuplicateGroup(
      id: 'g1',
      hashPrefix: 'deadbeefcafe',
      fileSize: 1024,
      memberCount: 3,
      totalWastedBytes: 2048,
      members: [
        ApiDuplicateMember(
          fileEntryId: 'f1',
          path: '/home/test/a.bin',
          name: 'a.bin',
          keepRecommended: true,
          modifiedAt: null,
        ),
        ApiDuplicateMember(
          fileEntryId: 'f2',
          path: '/home/test/backup/a.bin',
          name: 'a.bin',
          keepRecommended: false,
          modifiedAt: null,
        ),
      ],
    ),
  ];

  @override
  Future<List<ApiCleanupCandidate>> getCandidates({
    required String dbPath,
    required String taskId,
    String? category,
    int limit = 200,
  }) async => const [
    ApiCleanupCandidate(
      id: 'c1',
      fileEntryId: 'f2',
      path: '/home/test/.cache/blob.bin',
      name: 'blob.bin',
      fileType: 'file',
      category: 'application_cache',
      riskLevel: 'low',
      estimatedBytes: 1024,
      recommendation: 'review_and_clean',
      reason: '命中内置规则「应用缓存目录 (.cache)」',
    ),
  ];
}

void main() {
  Future<FakeAnalysisRepository> pumpPage(
    WidgetTester tester, {
    bool fail = false,
  }) async {
    final repo = FakeAnalysisRepository(fail: fail);
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          scanRepositoryProvider.overrideWithValue(_DoneScanRepository()),
          analysisRepositoryProvider.overrideWithValue(repo),
        ],
        child: const MaterialApp(home: ScanPage()),
      ),
    );
    // 启动一次「立即完成」的扫描，解锁分析面板。
    await tester.tap(find.byKey(const Key('scan-start-button')));
    await tester.pump(); // startScan + 第一次轮询 → completed
    await tester.pump(ScanController.pollInterval);
    await tester.pump(); // 轮询定时器触发 → 终态自清理
    return repo;
  }

  testWidgets('analysis panel appears only after completed scan', (
    tester,
  ) async {
    await pumpPage(tester);
    expect(find.text('文件分析'), findsOneWidget);
    expect(find.text('运行文件分析'), findsOneWidget);
    // 还没运行 → 没有结果卡片。
    expect(find.text('大文件 Top 1'), findsNothing);
  });

  testWidgets('run analysis shows summary, large files, dups and candidates', (
    tester,
  ) async {
    final repo = await pumpPage(tester);

    await tester.tap(find.byKey(const Key('analysis-run-button')));
    await tester.pump();
    await tester.pump(); // 等 run + 四路查询 Future 链完成

    expect(repo.runCount, 1);
    // 汇总
    expect(find.textContaining('哈希 3 个'), findsOneWidget);
    expect(find.textContaining('1 个副本 · 可释放 2.0 KiB'), findsOneWidget);
    expect(find.textContaining('清理候选 3 项'), findsOneWidget);
    // 大文件
    expect(find.text('大文件 Top 1'), findsOneWidget);
    expect(find.text('video.mp4'), findsOneWidget);
    // 分类统计
    expect(find.text('视频'), findsOneWidget);
    // 重复组：保留建议 + 哈希前缀
    expect(find.textContaining('sha256 deadbeefcafe…'), findsOneWidget);
    expect(find.textContaining('✓ 建议保留 · a.bin'), findsOneWidget);
    // 候选：风险与类别标签
    expect(find.text('低风险'), findsOneWidget);
    expect(find.textContaining('应用缓存 · blob.bin'), findsOneWidget);
  });

  testWidgets('analysis failure surfaces error text', (tester) async {
    await pumpPage(tester, fail: true);

    await tester.tap(find.byKey(const Key('analysis-run-button')));
    await tester.pump();
    await tester.pump();

    expect(find.textContaining('分析失败'), findsOneWidget);
    expect(find.textContaining('disk on fire'), findsOneWidget);
    expect(find.text('大文件 Top 1'), findsNothing);
  });
}
