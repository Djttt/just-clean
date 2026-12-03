import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/data/app_update_api.dart';
import 'package:spacepilot_desktop/src/rust/api.dart' as frb;

import 'test_fakes.dart';

void main() {
  testWidgets('loads persisted values into fields', (tester) async {
    await pumpApp(
      tester,
      location: '/settings',
      settings: {'scan.default_root': '/data/scan'},
    );
    await tester.pumpAndSettle();

    final field = tester.widget<TextField>(
      find.byKey(const Key('set-scan-root')),
    );
    expect(field.controller!.text, '/data/scan');
  });

  testWidgets('save writes setting and confirms', (tester) async {
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('set-quarantine-dir')),
      '/mnt/big/quarantine',
    );
    await tester.tap(find.byKey(const Key('set-save-quarantine')));
    await tester.pumpAndSettle();

    expect(fakes.settingsRepo.store['cleanup.quarantine_dir'],
        '/mnt/big/quarantine');
    expect(find.textContaining('已保存'), findsOneWidget);
  });

  testWidgets('cleanup mode chip persists (sprint 6)', (tester) async {
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('set-mode-trash')));
    await tester.pumpAndSettle();
    expect(fakes.settingsRepo.store['cleanup.mode'], 'native_trash');
    expect(
      find.textContaining('恢复请在那里操作'),
      findsOneWidget,
      reason: '选中回收站后说明文案应切换',
    );

    await tester.tap(find.byKey(const Key('set-mode-quarantine')));
    await tester.pumpAndSettle();
    expect(fakes.settingsRepo.store['cleanup.mode'], 'quarantine');
  });

  testWidgets('AI settings card visible (sprint 5)', (tester) async {
    tester.view.physicalSize = const Size(1200, 2600);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);
    await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('settings-ai-card')), findsOneWidget);
  });

  testWidgets('about: check update shows result (sprint 7)', (tester) async {
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();
    expect(find.text('v$kAppVersion'), findsOneWidget);

    await tapKey(tester, const Key('about-check-update'));
    await tester.pumpAndSettle();
    expect(find.textContaining('发现新版本 0.9.0'), findsOneWidget);
    expect(fakes.appInfo.checkUpdateCount, 1);
    expect(fakes.appInfo.lastFeedUrl, '', reason: '未配置更新源 → 空串走默认');

    fakes.appInfo.updateInfo = const frb.ApiUpdateInfo(
      current: '0.1.0',
      latest: '0.1.0',
      updateAvailable: false,
      notes: '',
      url: '',
    );
    await tapKey(tester, const Key('about-check-update'));
    await tester.pumpAndSettle();
    expect(find.textContaining('已是最新版本'), findsOneWidget);
  });

  testWidgets('about: update failure is shown gently (sprint 7)', (
    tester,
  ) async {
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();
    fakes.appInfo.updateError = 'offline';

    await tapKey(tester, const Key('about-check-update'));
    await tester.pumpAndSettle();
    expect(find.textContaining('检查更新失败'), findsOneWidget);
  });

  testWidgets('about: consistency report summary (sprint 7)', (
    tester,
  ) async {
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();

    await tapKey(tester, const Key('about-consistency-check'));
    await tester.pumpAndSettle();
    expect(find.textContaining('隔离区状态正常'), findsOneWidget);

    fakes.appInfo.consistencyReport = const frb.ApiConsistencyReport(
      ok: false,
      orphanFiles: ['/q/a'],
      missingFiles: ['/q/b', '/q/c'],
      staleOperations: [],
    );
    await tapKey(tester, const Key('about-consistency-check'));
    await tester.pumpAndSettle();
    expect(
      find.textContaining('孤儿文件 1 · 记录丢失 2 · 未完成操作 0'),
      findsOneWidget,
    );
  });
}
