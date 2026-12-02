import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

void main() {
  testWidgets('no task: empty state with scan CTA', (tester) async {
    await pumpApp(tester, location: '/results');
    await tester.pumpAndSettle();
    expect(find.text('还没有可用的扫描结果'), findsOneWidget);
    await tapKey(tester, const Key('results-cta-scan'));
    await tester.pumpAndSettle();
    expect(find.text('磁盘扫描'), findsOneWidget);
  });

  testWidgets('restored task shows hint, previews and entries', (tester) async {
    await pumpApp(tester, location: '/results', latestTask: sampleTask);
    await tester.pumpAndSettle();

    expect(find.textContaining('这是上次扫描的结果'), findsOneWidget);
    expect(find.byKey(const Key('results-donut')), findsOneWidget);
    // 大文件预览 + 重复组预览来自 fake 数据。
    expect(find.text('video.mp4'), findsOneWidget);
    expect(find.textContaining('sha256 deadbeefcafe…'), findsWidgets);

    await tapKey(tester, const Key('results-open-large'));
    await tester.pumpAndSettle();
    expect(find.text('大文件'), findsWidgets);
  });

  testWidgets('cleanup entry navigates to 清理中心', (tester) async {
    await pumpApp(tester, location: '/results', latestTask: sampleTask);
    await tester.pumpAndSettle();
    // ListView 懒构建：先滚到视口内再点。
    await tester.scrollUntilVisible(
      find.byKey(const Key('results-open-cleanup')),
      200,
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('results-open-cleanup')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('cleanup-candidates-card')), findsOneWidget);
  });
}
