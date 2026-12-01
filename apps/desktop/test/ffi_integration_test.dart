// 真实 Dart→Rust 调用验证（Sprint 0 验收：Flutter 能调用 Rust 拿到磁盘信息）。
//
// 需要预先构建 cdylib 并指定路径（在 CI / 开发机上）：
//   cargo build --release -p ffi
//   SPACEPILOT_FFI_LIB=../../target/release/librust_lib_spacepilot_desktop.so flutter test
//
// 未设置 SPACEPILOT_FFI_LIB 时本文件跳过（widget 测试不需要原生库）。
@TestOn('vm')
library;

import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:spacepilot_desktop/src/rust/api.dart';
import 'package:spacepilot_desktop/src/rust/frb_generated.dart';

void main() {
  final libPath = Platform.environment['SPACEPILOT_FFI_LIB'];

  final skip = libPath == null ? 'set SPACEPILOT_FFI_LIB to run real ffi tests' : false;

  setUpAll(() async {
    if (libPath != null) {
      await RustLib.init(externalLibrary: ExternalLibrary.open(libPath));
    }
  });

  test('real ffi: getDiskInfos returns mounted disks', () async {
    final disks = await getDiskInfos();
    expect(disks, isNotEmpty);
    expect(disks.every((d) => d.usedBytes <= d.totalBytes), isTrue);
    if (!Platform.isWindows) {
      expect(disks.any((d) => d.mountPoint == '/'), isTrue);
    }
  }, skip: skip);

  test('real ffi: initDatabase creates full schema', () async {
    final tmp = Directory.systemTemp.createTempSync('spacepilot-ffi');
    try {
      final first = await initDatabase(path: '${tmp.path}/spacepilot.db');
      expect(first.schemaVersion, 1);
      expect(first.tables, 15);
      expect(first.appliedMigrations.map((e) => e.toInt()).toList(), [1]);

      final second = await initDatabase(path: '${tmp.path}/spacepilot.db');
      expect(second.appliedMigrations, isEmpty);
      expect(second.tables, 15);
    } finally {
      tmp.deleteSync(recursive: true);
    }
  }, skip: skip);
}
