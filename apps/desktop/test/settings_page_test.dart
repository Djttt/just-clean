import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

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
    await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('settings-ai-card')), findsOneWidget);
  });
}
