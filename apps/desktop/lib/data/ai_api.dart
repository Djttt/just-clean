import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../src/rust/api.dart' as frb;

/// AI 门面（Sprint 5）；widget 测试注入 fake，真实实现走 frb。
abstract class AiRepository {
  Future<frb.ApiAiAnalysis> analyzeFile({
    required String dbPath,
    required String fileId,
  });

  Future<frb.ApiAiAnalysis> diskSummary({
    required String dbPath,
    required String taskId,
  });

  Future<frb.ApiAgentReply> agentChat({
    required String dbPath,
    required String taskId,
    required String question,
  });

  Future<List<frb.ApiAiAnalysis>> listAnalyses({
    required String dbPath,
    int limit = 20,
  });

  /// 设置页「测试连接」；失败抛异常（消息面向用户）。
  Future<String> testCloud({required String dbPath});

  Future<frb.ApiModelStatus> modelStatus();
  Future<frb.ApiModelStatus> downloadModel();
}

/// 真实实现 — flutter_rust_bridge 异步函数（云调用在 Rust 侧 spawn_blocking）。
class FrbAiRepository implements AiRepository {
  const FrbAiRepository();

  @override
  Future<frb.ApiAiAnalysis> analyzeFile({
    required String dbPath,
    required String fileId,
  }) => frb.aiAnalyzeFile(dbPath: dbPath, fileId: fileId);

  @override
  Future<frb.ApiAiAnalysis> diskSummary({
    required String dbPath,
    required String taskId,
  }) => frb.aiDiskSummary(dbPath: dbPath, taskId: taskId);

  @override
  Future<frb.ApiAgentReply> agentChat({
    required String dbPath,
    required String taskId,
    required String question,
  }) => frb.agentChat(dbPath: dbPath, taskId: taskId, question: question);

  @override
  Future<List<frb.ApiAiAnalysis>> listAnalyses({
    required String dbPath,
    int limit = 20,
  }) => frb.aiListAnalyses(dbPath: dbPath, limit: limit);

  @override
  Future<String> testCloud({required String dbPath}) =>
      frb.aiTestCloud(dbPath: dbPath);

  @override
  Future<frb.ApiModelStatus> modelStatus() => frb.aiModelStatus();

  @override
  Future<frb.ApiModelStatus> downloadModel() => frb.aiDownloadModel();
}

final aiRepositoryProvider = Provider<AiRepository>(
  (ref) => const FrbAiRepository(),
);
