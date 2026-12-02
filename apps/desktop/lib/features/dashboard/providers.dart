import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/disk_api.dart';
import '../../src/rust/api.dart';

/// 生产环境注入 [FrbDiskRepository]；测试用 override 注入 fake。
final diskRepositoryProvider = Provider<DiskRepository>(
  (ref) => const FrbDiskRepository(),
);

/// F01 磁盘概览数据源。
final diskInfosProvider = FutureProvider<List<ApiDiskInfo>>(
  (ref) => ref.watch(diskRepositoryProvider).getDiskInfos(),
);
