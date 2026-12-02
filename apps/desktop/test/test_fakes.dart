import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/app.dart';
import 'package:spacepilot_desktop/data/analysis_api.dart';
import 'package:spacepilot_desktop/data/cleanup_api.dart';
import 'package:spacepilot_desktop/data/disk_api.dart';
import 'package:spacepilot_desktop/features/dashboard/providers.dart';
import 'package:spacepilot_desktop/data/scan_api.dart';
import 'package:spacepilot_desktop/data/settings_api.dart';
import 'package:spacepilot_desktop/src/rust/api.dart';

/// widget 测试共享 fake（不加载原生 cdylib）。

ApiDiskInfo diskRow(
  String mount,
  String fs,
  int totalGiB,
  int usedGiB, {
  String? volume,
}) => ApiDiskInfo(
  mountPoint: mount,
  volumeName: volume,
  filesystem: fs,
  totalBytes: BigInt.from(totalGiB) * BigInt.from(1 << 30),
  availableBytes: BigInt.from(totalGiB - usedGiB) * BigInt.from(1 << 30),
  usedBytes: BigInt.from(usedGiB) * BigInt.from(1 << 30),
  platform: 'linux',
);

ApiScanSnapshot snap(
  String status, {
  String taskId = 'task-1',
  int files = 0,
  int dirs = 0,
  int bytes = 0,
  int errors = 0,
  String? currentPath,
}) => ApiScanSnapshot(
  taskId: taskId,
  roots: const ['/home/test'],
  status: status,
  filesScanned: BigInt.from(files),
  dirsScanned: BigInt.from(dirs),
  bytesScanned: BigInt.from(bytes),
  errorsCount: BigInt.from(errors),
  currentPath: currentPath,
);

class FakeDiskRepository implements DiskRepository {
  FakeDiskRepository([List<ApiDiskInfo>? disks])
    : disks = disks ?? [diskRow('/', 'ext4', 100, 60)];

  final List<ApiDiskInfo> disks;

  @override
  Future<List<ApiDiskInfo>> getDiskInfos() async => disks;

  @override
  Future<ApiDbStatus> initDatabase(String path) async =>
      throw UnimplementedError();
}

class FakeScanRepository implements ScanRepository {
  FakeScanRepository({this.script = const [], this.latestTask});

  /// getSnapshot 依脚本推进（模拟 Rust 侧状态机）。
  final List<ApiScanSnapshot> script;
  ApiTaskSummary? latestTask;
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
    if (script.isEmpty) return null;
    final s = script[pollCount.clamp(0, script.length - 1)];
    pollCount++;
    return s;
  }

  @override
  Future<ApiTaskSummary?> getLatestScanTask({required String dbPath}) async =>
      latestTask;

  @override
  Future<void> pauseScan(String taskId) async => lastPaused = taskId;

  @override
  Future<void> resumeScan(String taskId) async => lastResumed = taskId;

  @override
  Future<void> cancelScan(String taskId) async => lastCancelled = taskId;
}

const defaultSummary = ApiAnalysisSummary(
  filesHashed: 3,
  hashesReused: 0,
  hashErrors: 0,
  duplicateGroups: 1,
  duplicateCopies: 1,
  wastedBytes: 2048,
  ruleCandidates: 1,
  duplicateCandidates: 1,
  largeCandidates: 1,
  candidatesTotal: 3,
  candidatesBytes: 5000,
);

final defaultLargeFiles = [
  const ApiFileRow(
    id: 'f1',
    path: '/home/test/video.mp4',
    name: 'video.mp4',
    fileType: 'video',
    sizeBytes: 3072,
    modifiedAt: null,
  ),
  const ApiFileRow(
    id: 'f9',
    path: '/home/test/iso/ubuntu.iso',
    name: 'ubuntu.iso',
    fileType: 'archive',
    sizeBytes: 2048,
    modifiedAt: null,
  ),
];

const defaultCategoryStats = [
  ApiCategoryStat(fileType: 'video', fileCount: 1, totalBytes: 3072),
  ApiCategoryStat(fileType: 'file', fileCount: 9, totalBytes: 1928),
];

final defaultDupGroups = [
  const ApiDuplicateGroup(
    id: 'g1',
    hashPrefix: 'deadbeefcafe',
    fileSize: 1024,
    memberCount: 2,
    totalWastedBytes: 1024,
    members: [
      ApiDuplicateMember(
        fileEntryId: 'f2',
        path: '/home/test/a.bin',
        name: 'a.bin',
        keepRecommended: true,
        modifiedAt: null,
      ),
      ApiDuplicateMember(
        fileEntryId: 'f3',
        path: '/home/test/backup/a.bin',
        name: 'a.bin',
        keepRecommended: false,
        modifiedAt: null,
      ),
    ],
  ),
];

final defaultCandidates = [
  const ApiCleanupCandidate(
    id: 'c1',
    fileEntryId: 'f3',
    path: '/home/test/backup/a.bin',
    name: 'a.bin',
    fileType: 'file',
    category: 'duplicate_file',
    riskLevel: 'low',
    estimatedBytes: 1024,
    recommendation: 'quarantine',
    reason: '与 /home/test/a.bin 内容相同（sha256）',
  ),
  const ApiCleanupCandidate(
    id: 'c2',
    fileEntryId: 'f4',
    path: '/home/test/.cache/blob.bin',
    name: 'blob.bin',
    fileType: 'file',
    category: 'application_cache',
    riskLevel: 'safe',
    estimatedBytes: 512,
    recommendation: 'quarantine',
    reason: '命中内置规则「应用缓存目录 (.cache)」',
  ),
];

class FakeAnalysisRepository implements AnalysisRepository {
  FakeAnalysisRepository({this.fail = false});

  final bool fail;
  int runCount = 0;
  int? lastMinSize;
  String? lastSortBy;

  List<ApiFileRow> largeFiles = defaultLargeFiles;
  List<ApiCategoryStat> categories = defaultCategoryStats;
  List<ApiDuplicateGroup> duplicates = defaultDupGroups;
  List<ApiCleanupCandidate> candidates = defaultCandidates;

  @override
  Future<ApiAnalysisSummary> runAnalysis({
    required String dbPath,
    required String taskId,
  }) async {
    runCount++;
    if (fail) throw Exception('disk on fire');
    return defaultSummary;
  }

  @override
  Future<List<ApiFileRow>> getLargeFiles({
    required String dbPath,
    required String taskId,
    int minSizeBytes = 0,
    int limit = 100,
    String sortBy = 'size_desc',
  }) async {
    lastMinSize = minSizeBytes;
    lastSortBy = sortBy;
    return largeFiles.take(limit).where((f) => f.sizeBytes >= minSizeBytes).toList();
  }

  @override
  Future<List<ApiCategoryStat>> getCategoryStats({
    required String dbPath,
    required String taskId,
  }) async => categories;

  @override
  Future<List<ApiDuplicateGroup>> getDuplicateGroups({
    required String dbPath,
    required String taskId,
    int limit = 50,
  }) async => duplicates;

  @override
  Future<List<ApiCleanupCandidate>> getCandidates({
    required String dbPath,
    required String taskId,
    String? category,
    int limit = 200,
  }) async =>
      candidates.where((c) => category == null || c.category == category).toList();
}

class FakeCleanupRepository implements CleanupRepository {
  List<String> lastExecuteIds = const [];
  int executeCount = 0;
  List<ApiQuarantineItem> quarantine = [
    ApiQuarantineItem(
      id: 'q1',
      operationId: 'op1',
      originalPath: '/home/test/.cache/blob.bin',
      quarantinePath: '/home/dj/.spacepilot/quarantine/q1__blob.bin',
      fileSize: 512,
      fileHash: 'ab' * 32,
      status: 'quarantined',
      quarantinedAt: 1700000000000,
      restoredAt: null,
    ),
  ];
  List<ApiCleanupOperation> operations = [
    const ApiCleanupOperation(
      id: 'op1',
      planId: 'p1',
      status: 'completed',
      operationType: 'quarantine',
      requestedBytes: 1536,
      actualBytes: 1536,
      errorMessage: null,
      startedAt: 1700000000000,
      completedAt: 1700000001000,
    ),
  ];

  @override
  Future<ApiCleanupPreview> previewCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
  }) async => ApiCleanupPreview(
    items: [
      for (final id in candidateIds)
        ApiCleanupPreviewItem(
          candidateId: id,
          path: '/home/test/$id',
          name: '$id.bin',
          riskLevel: 'low',
          estimatedBytes: 1024,
          include: true,
          rejectReason: null,
        ),
    ],
    includedCount: candidateIds.length,
    rejectedCount: 0,
    estimatedBytes: 1024 * candidateIds.length,
  );

  @override
  Future<ApiCleanupExecution> executeCleanup({
    required String dbPath,
    required String taskId,
    required List<String> candidateIds,
    required String quarantineDir,
    required bool confirm,
  }) async {
    executeCount++;
    lastExecuteIds = candidateIds;
    return ApiCleanupExecution(
      planId: 'plan-1',
      operationId: 'op-${executeCount.toString().padLeft(2, '0')}',
      status: 'completed',
      quarantinedCount: candidateIds.length,
      failedCount: 0,
      actualBytes: 1024 * candidateIds.length,
      failures: const [],
    );
  }

  @override
  Future<List<ApiQuarantineItem>> listQuarantine({
    required String dbPath,
    String? status,
    int limit = 100,
  }) async => quarantine.where((i) => status == null || i.status == status).toList();

  @override
  Future<ApiQuarantineItem> restoreQuarantine({
    required String dbPath,
    required String itemId,
  }) async {
    quarantine = [
      for (final i in quarantine)
        if (i.id == itemId)
          ApiQuarantineItem(
            id: i.id,
            operationId: i.operationId,
            originalPath: i.originalPath,
            quarantinePath: i.quarantinePath,
            fileSize: i.fileSize,
            fileHash: i.fileHash,
            status: 'restored',
            quarantinedAt: i.quarantinedAt,
            restoredAt: 1700000002000,
          )
        else
          i,
    ];
    return quarantine.firstWhere((i) => i.id == itemId);
  }

  @override
  Future<ApiQuarantineItem> purgeQuarantine({
    required String dbPath,
    required String itemId,
  }) async {
    quarantine = [
      for (final i in quarantine)
        if (i.id == itemId)
          ApiQuarantineItem(
            id: i.id,
            operationId: i.operationId,
            originalPath: i.originalPath,
            quarantinePath: i.quarantinePath,
            fileSize: i.fileSize,
            fileHash: i.fileHash,
            status: 'purged',
            quarantinedAt: i.quarantinedAt,
            restoredAt: null,
          )
        else
          i,
    ];
    return quarantine.firstWhere((i) => i.id == itemId);
  }

  @override
  Future<List<ApiCleanupOperation>> listOperations({
    required String dbPath,
    int limit = 20,
  }) async => operations.take(limit).toList();
}

class FakeSettingsRepository implements SettingsRepository {
  FakeSettingsRepository([Map<String, String>? initial])
    : store = {...?initial};

  final Map<String, String> store;

  @override
  Future<List<ApiSetting>> getSettings({required String dbPath}) async => [
    for (final e in store.entries)
      ApiSetting(key: e.key, value: e.value),
  ];

  @override
  Future<void> setSetting({
    required String dbPath,
    required String key,
    required String value,
  }) async {
    store[key] = value;
  }
}

/// 一轮测试的全部 fake + 外壳启动。
class AppFakes {
  AppFakes({
    List<ApiDiskInfo>? disks,
    List<ApiScanSnapshot>? scanScript,
    ApiTaskSummary? latestTask,
    bool failAnalysis = false,
    Map<String, String>? settings,
  }) : disk = FakeDiskRepository(disks),
       scan = FakeScanRepository(
         script: scanScript ?? const [],
         latestTask: latestTask,
       ),
       analysis = FakeAnalysisRepository(fail: failAnalysis),
       cleanup = FakeCleanupRepository(),
       settingsRepo = FakeSettingsRepository(settings);

  final FakeDiskRepository disk;
  final FakeScanRepository scan;
  final FakeAnalysisRepository analysis;
  final FakeCleanupRepository cleanup;
  final FakeSettingsRepository settingsRepo;
}

Future<AppFakes> pumpApp(
  WidgetTester tester, {
  String location = '/',
  List<ApiDiskInfo>? disks,
  List<ApiScanSnapshot>? scanScript,
  ApiTaskSummary? latestTask,
  bool failAnalysis = false,
  Map<String, String>? settings,
}) async {
  final fakes = AppFakes(
    disks: disks,
    scanScript: scanScript,
    latestTask: latestTask,
    failAnalysis: failAnalysis,
    settings: settings,
  );
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        diskRepositoryProvider.overrideWithValue(fakes.disk),
        scanRepositoryProvider.overrideWithValue(fakes.scan),
        analysisRepositoryProvider.overrideWithValue(fakes.analysis),
        cleanupRepositoryProvider.overrideWithValue(fakes.cleanup),
        settingsRepositoryProvider.overrideWithValue(fakes.settingsRepo),
      ],
      child: SpacePilotApp(initialLocation: location),
    ),
  );
  return fakes;
}

/// 滚动到 key 处再点（SingleChildScrollView 里 tap 落空的坑）。
Future<void> tapKey(WidgetTester tester, Key key) async {
  final finder = find.byKey(key);
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pump();
}

const sampleTask = ApiTaskSummary(
  taskId: 'task-old',
  status: 'completed',
  filesScanned: 1234,
  bytesScanned: 5000,
  errorsCount: 0,
  completedAt: 1700000000000,
);
