import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/app.dart';
import 'package:spacepilot_desktop/data/analysis_api.dart';
import 'package:spacepilot_desktop/data/cleanup_api.dart';
import 'package:spacepilot_desktop/data/scan_api.dart';
import 'package:spacepilot_desktop/data/settings_api.dart';
import 'package:spacepilot_desktop/features/dashboard/providers.dart';

import 'test_fakes.dart';

void main() {
  testWidgets('lists disks with mount, fs and usage bar', (tester) async {
    await pumpApp(
      tester,
      disks: [
        diskRow('/', 'ext4', 100, 60),
        diskRow('/data', 'ntfs', 500, 100, volume: 'Data'),
      ],
    );
    await tester.pumpAndSettle();

    expect(find.textContaining('/ · ext4'), findsOneWidget);
    expect(find.text('Data'), findsOneWidget);
    expect(find.textContaining('60.0 GiB / 100.0 GiB'), findsOneWidget);
  });

  testWidgets('volume-less disk falls back to mount point as title', (
    tester,
  ) async {
    await pumpApp(tester, disks: [diskRow('/', 'ext4', 100, 60)]);
    await tester.pumpAndSettle();
    expect(find.text('/'), findsWidgets);
  });

  testWidgets('empty disk list shows hint', (tester) async {
    await pumpApp(tester, disks: []);
    await tester.pumpAndSettle();
    expect(find.text('未发现已挂载的磁盘'), findsOneWidget);
  });

  testWidgets('no scan record: CTA text, no result button', (tester) async {
    await pumpApp(tester);
    await tester.pumpAndSettle();
    expect(find.textContaining('还没有扫描记录'), findsOneWidget);
    expect(find.byKey(const Key('dashboard-open-results')), findsNothing);
    expect(find.byKey(const Key('dashboard-donut')), findsNothing);
  });

  testWidgets('last scan summary + donut + open results', (tester) async {
    await pumpApp(tester, latestTask: sampleTask);
    await tester.pumpAndSettle();

    expect(
      find.textContaining('上次扫描：1234 个文件 · 4.9 KiB'),
      findsOneWidget,
    );
    expect(find.byKey(const Key('dashboard-donut')), findsOneWidget);
    // 甜甜圈图例（假数据：视频 3.0 KiB · 61%）。
    expect(find.textContaining('视频'), findsWidgets);
    expect(find.byKey(const Key('dashboard-open-results')), findsOneWidget);
  });

  testWidgets('CTA navigates to scan page', (tester) async {
    await pumpApp(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('dashboard-cta-scan')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('scan-root-field')), findsOneWidget);
  });

  testWidgets('recent operations card renders log rows', (tester) async {
    await pumpApp(tester);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('dashboard-recent-ops')), findsOneWidget);
    expect(find.textContaining('完成 · 释放 1.5 KiB'), findsOneWidget);
  });

  testWidgets('disk repository error is surfaced', (tester) async {
    final fakes = AppFakes();
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          diskRepositoryProvider.overrideWith(
            (ref) => throw StateError('ffi down'),
          ),
          scanRepositoryProvider.overrideWithValue(fakes.scan),
          analysisRepositoryProvider.overrideWithValue(fakes.analysis),
          cleanupRepositoryProvider.overrideWithValue(fakes.cleanup),
          settingsRepositoryProvider.overrideWithValue(fakes.settingsRepo),
        ],
        child: const SpacePilotApp(),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('读取磁盘信息失败'), findsOneWidget);
  });
  testWidgets('first run shows onboarding, close persists (sprint 7)', (
    tester,
  ) async {
    final fakes = await pumpApp(tester, settings: const {});
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('onboarding-dialog')), findsOneWidget);
    expect(find.textContaining('AI 永远没有直接删除'), findsOneWidget);

    await tester.tap(find.byKey(const Key('onboarding-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('onboarding-dialog')), findsNothing);
    expect(fakes.settingsRepo.store['ui.onboarded'], 'true');
  });

  testWidgets('already onboarded: no dialog (sprint 7)', (tester) async {
    await pumpApp(tester, settings: const {'ui.onboarded': 'true'});
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('onboarding-dialog')), findsNothing);
  });
}
