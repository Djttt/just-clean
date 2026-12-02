import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/data/disk_api.dart';
import 'package:spacepilot_desktop/features/dashboard/dashboard_page.dart';
import 'package:spacepilot_desktop/features/dashboard/providers.dart';
import 'package:spacepilot_desktop/src/rust/api.dart';

/// 不触碰原生库的 fake（widget 测试不加载 cdylib）。
class FakeDiskRepository implements DiskRepository {
  FakeDiskRepository(this.disks);

  final List<ApiDiskInfo> disks;

  @override
  Future<List<ApiDiskInfo>> getDiskInfos() async => disks;

  @override
  Future<ApiDbStatus> initDatabase(String path) async =>
      throw UnimplementedError('not needed in dashboard tests');
}

ApiDiskInfo _disk(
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

void main() {
  Future<void> pump(WidgetTester tester, List<ApiDiskInfo> disks) =>
      tester.pumpWidget(
        ProviderScope(
          overrides: [
            diskRepositoryProvider.overrideWithValue(FakeDiskRepository(disks)),
          ],
          child: const MaterialApp(home: DashboardPage()),
        ),
      );

  testWidgets('lists disks with mount, fs and usage bar', (tester) async {
    await pump(tester, [
      _disk('/', 'ext4', 100, 60),
      _disk('/data', 'ntfs', 500, 100, volume: 'Data'),
    ]);
    await tester.pumpAndSettle();

    expect(find.textContaining('/ · ext4'), findsOneWidget);
    expect(find.text('Data'), findsOneWidget);
    expect(find.textContaining('60.0 GiB / 100.0 GiB'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsNWidgets(2));
  });

  testWidgets('volume-less disk falls back to mount point as title', (
    tester,
  ) async {
    await pump(tester, [_disk('/', 'ext4', 100, 60)]);
    await tester.pumpAndSettle();
    expect(find.text('/'), findsWidgets);
  });

  testWidgets('empty disk list shows hint', (tester) async {
    await pump(tester, []);
    await tester.pumpAndSettle();
    expect(find.text('未发现已挂载的磁盘'), findsOneWidget);
  });

  testWidgets('error state is surfaced', (tester) async {
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          diskRepositoryProvider.overrideWith(
            (ref) => throw StateError('ffi down'),
          ),
        ],
        child: const MaterialApp(home: DashboardPage()),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('读取磁盘信息失败'), findsOneWidget);
  });
}
