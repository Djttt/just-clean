import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_fakes.dart';

/// Sprint 5：结果页 AI 面板 + 设置页 AI 区块。
void main() {
  // 结果页是长 ListView：放大视口，确保 AI 区被构建。
  void bigSurface(WidgetTester tester) {
    tester.view.physicalSize = const Size(1200, 2600);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);
  }

  testWidgets('离线自动生成本地摘要（无需任何配置）', (tester) async {
    bigSurface(tester);
    final fakes = await pumpApp(
      tester,
      location: '/results',
      latestTask: sampleTask,
    );
    await tester.pumpAndSettle();

    expect(fakes.ai.summaryCount, 1);
    expect(find.byKey(const Key('ai-summary-card')), findsOneWidget);
    // provider 徽标 + 解释文本都含「本地分析」。
    expect(
      find.descendant(
        of: find.byKey(const Key('ai-provider-badge')),
        matching: find.text('本地分析'),
      ),
      findsOneWidget,
    );
    expect(find.textContaining('共 5 个文件'), findsOneWidget);
    expect(find.textContaining('置信度 60%'), findsOneWidget);
  });

  testWidgets('云端回复显示 Anthropic 徽标与解释', (tester) async {
    bigSurface(tester);
    await pumpApp(
      tester,
      location: '/results',
      latestTask: sampleTask,
      aiCloudStyle: true,
    );
    await tester.pumpAndSettle();

    expect(find.text('Anthropic 云端'), findsOneWidget);
    expect(find.textContaining('视频目录占用最多'), findsOneWidget);
    expect(find.textContaining('置信度 88%'), findsOneWidget);
  });

  testWidgets('摘要失败显示错误并可重试', (tester) async {
    bigSurface(tester);
    final fakes = await pumpApp(
      tester,
      location: '/results',
      latestTask: sampleTask,
      failAiSummary: true,
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('AI 摘要失败'), findsOneWidget);

    await tapKey(tester, const Key('ai-summarize-button'));
    await tester.pumpAndSettle();
    expect(fakes.ai.summaryCount, 2);
  });

  testWidgets('未启用云端时提问返回本地提示', (tester) async {
    bigSurface(tester);
    final fakes = await pumpApp(
      tester,
      location: '/results',
      latestTask: sampleTask,
    );
    await tester.pumpAndSettle();

    await tester.enterText(find.byKey(const Key('ai-chat-field')), '哪里占空间？');
    await tester.pump();
    await tester.tap(find.byKey(const Key('ai-ask-button')));
    await tester.pumpAndSettle();

    expect(fakes.ai.chatCount, 1);
    expect(fakes.ai.lastQuestion, '哪里占空间？');
    expect(find.byKey(const Key('ai-reply-card')), findsOneWidget);
    expect(find.textContaining('云端 AI 未启用'), findsOneWidget);
  });

  testWidgets('云端回答带计划提示', (tester) async {
    bigSurface(tester);
    await pumpApp(
      tester,
      location: '/results',
      latestTask: sampleTask,
      aiCloudStyle: true,
    );
    await tester.pumpAndSettle();

    await tester.enterText(find.byKey(const Key('ai-chat-field')), '帮我规划清理');
    await tester.pump();
    await tester.tap(find.byKey(const Key('ai-ask-button')));
    await tester.pumpAndSettle();

    expect(find.textContaining('get_cache_candidates'), findsOneWidget);
    expect(find.textContaining('已生成清理计划'), findsOneWidget);
  });

  testWidgets('设置页保存 AI 配置（双协议 + key）', (tester) async {
    bigSurface(tester);
    final fakes = await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('set-ai-cloud-switch')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('set-ai-provider-dd')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('OpenAI 兼容').last);
    await tester.pumpAndSettle();

    await tester.enterText(find.byKey(const Key('set-ai-base-url')), 'https://gw.local/v1');
    await tester.enterText(find.byKey(const Key('set-ai-key')), 'sk-abc');
    await tapKey(tester, const Key('set-ai-save'));
    await tester.pumpAndSettle();

    expect(fakes.settingsRepo.store['ai.cloud_enabled'], 'true');
    expect(fakes.settingsRepo.store['ai.provider'], 'openai');
    expect(fakes.settingsRepo.store['ai.base_url'], 'https://gw.local/v1');
    expect(fakes.settingsRepo.store['ai.api_key'], 'sk-abc');
    expect(find.textContaining('AI 设置已保存'), findsOneWidget);
  });

  testWidgets('设置页模型状态与下载按钮', (tester) async {
    bigSurface(tester); // AboutCard 挤下去了，放大视口保证 AI 区被构建
    await pumpApp(tester, location: '/settings');
    await tester.pumpAndSettle();

    expect(
      find.textContaining('file-classifier-mini v1 未下载'),
      findsOneWidget,
    );
    await tapKey(tester, const Key('set-ai-download'));
    await tester.pumpAndSettle();
    expect(find.textContaining('file-classifier-mini v1 已就绪'), findsOneWidget);
  });
}
