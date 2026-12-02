import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/ai_api.dart';
import '../../data/scan_api.dart' show defaultDbPath;
import '../../src/rust/api.dart' as frb;

/// AI 面板状态：磁盘摘要 + Agent 对话 + 本地模型。
class AiUiState {
  const AiUiState({
    this.summary,
    this.summaryBusy = false,
    this.summaryError,
    this.reply,
    this.chatBusy = false,
    this.chatError,
    this.model,
    this.modelBusy = false,
    this.modelMessage,
  });

  final frb.ApiAiAnalysis? summary;
  final bool summaryBusy;
  final String? summaryError;

  final frb.ApiAgentReply? reply;
  final bool chatBusy;
  final String? chatError;

  final frb.ApiModelStatus? model;
  final bool modelBusy;
  final String? modelMessage;

  bool get hasSummary => summary != null;

  AiUiState copyWith({
    frb.ApiAiAnalysis? summary,
    bool? summaryBusy,
    String? summaryError,
    bool clearSummaryError = false,
    frb.ApiAgentReply? reply,
    bool? chatBusy,
    String? chatError,
    bool clearChatError = false,
    frb.ApiModelStatus? model,
    bool? modelBusy,
    String? modelMessage,
  }) => AiUiState(
    summary: summary ?? this.summary,
    summaryBusy: summaryBusy ?? this.summaryBusy,
    summaryError:
        clearSummaryError ? null : (summaryError ?? this.summaryError),
    reply: reply ?? this.reply,
    chatBusy: chatBusy ?? this.chatBusy,
    chatError: clearChatError ? null : (chatError ?? this.chatError),
    model: model ?? this.model,
    modelBusy: modelBusy ?? this.modelBusy,
    modelMessage: modelMessage ?? this.modelMessage,
  );
}

class AiController extends Notifier<AiUiState> {
  AiRepository get _repo => ref.read(aiRepositoryProvider);
  String get _db => defaultDbPath();

  @override
  AiUiState build() => const AiUiState();

  /// 磁盘摘要（结果页）；离线自动启发式，无需任何配置。
  Future<void> summarize(String taskId) async {
    state = state.copyWith(summaryBusy: true, clearSummaryError: true);
    try {
      final s = await _repo.diskSummary(dbPath: _db, taskId: taskId);
      state = state.copyWith(summary: s, summaryBusy: false);
    } catch (e) {
      state = state.copyWith(
        summaryBusy: false,
        summaryError: 'AI 摘要失败：$e',
      );
    }
  }

  /// Agent 对话（只读工具 + 建计划，绝不执行删除）。
  Future<void> ask(String taskId, String question) async {
    state = state.copyWith(chatBusy: true, clearChatError: true);
    try {
      final r = await _repo.agentChat(
        dbPath: _db,
        taskId: taskId,
        question: question,
      );
      state = state.copyWith(reply: r, chatBusy: false);
    } catch (e) {
      state = state.copyWith(chatBusy: false, chatError: '对话失败：$e');
    }
  }

  Future<void> loadModel() async {
    try {
      final m = await _repo.modelStatus();
      state = state.copyWith(model: m);
    } catch (_) {
      // 状态读取失败不打扰用户。
    }
  }

  Future<void> downloadModel() async {
    state = state.copyWith(modelBusy: true, modelMessage: null);
    try {
      final m = await _repo.downloadModel();
      state = state.copyWith(model: m, modelBusy: false, modelMessage: '模型已就绪');
    } catch (e) {
      state = state.copyWith(
        modelBusy: false,
        modelMessage: '下载失败：$e',
      );
    }
  }
}

final aiControllerProvider = NotifierProvider<AiController, AiUiState>(
  AiController.new,
);

/// provider wire 值 → 展示名。
String aiProviderLabel(String wire) => switch (wire) {
  'local_heuristic' => '本地分析',
  'anthropic' => 'Anthropic 云端',
  'openai' => 'OpenAI 兼容云端',
  _ => wire,
};
