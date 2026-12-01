import '../src/rust/api.dart' as frb;

/// FFI 门面（Claude.md §3.3 命令接口的最小子集）。
///
/// 抽象出来的目的：widget 测试不加载原生库，真实实现只在运行时调用 Rust。
abstract class DiskRepository {
  Future<List<frb.ApiDiskInfo>> getDiskInfos();

  Future<frb.ApiDbStatus> initDatabase(String path);
}

/// 真实实现 — flutter_rust_bridge 生成的函数。
class FrbDiskRepository implements DiskRepository {
  const FrbDiskRepository();

  @override
  Future<List<frb.ApiDiskInfo>> getDiskInfos() => frb.getDiskInfos();

  @override
  Future<frb.ApiDbStatus> initDatabase(String path) =>
      frb.initDatabase(path: path);
}
