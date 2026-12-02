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

  final skip = libPath == null
      ? 'set SPACEPILOT_FFI_LIB to run real ffi tests'
      : false;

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
      expect(first.schemaVersion, 3);
      expect(first.tables, 15);
      expect(first.appliedMigrations.map((e) => e.toInt()).toList(), [1, 2, 3]);

      final second = await initDatabase(path: '${tmp.path}/spacepilot.db');
      expect(second.appliedMigrations, isEmpty);
      expect(second.tables, 15);
    } finally {
      tmp.deleteSync(recursive: true);
    }
  }, skip: skip);

  // Sprint 1 验收：扫描授权目录，正确统计文件数量和空间占用。
  test('real ffi: scan counts files/bytes and persists to sqlite', () async {
    const terminal = {'completed', 'cancelled', 'failed'};
    final tmp = Directory.systemTemp.createTempSync('spacepilot-scan');
    try {
      // 扫描树与 db 分开，scan.db 不会被计入统计。
      Directory('${tmp.path}/tree/sub').createSync(recursive: true);
      File('${tmp.path}/tree/a.txt').writeAsStringSync('x' * 100);
      File('${tmp.path}/tree/.hidden').writeAsStringSync('x' * 7);
      File('${tmp.path}/tree/sub/b.bin').writeAsStringSync('x' * 250);
      File('${tmp.path}/tree/sub/c.jpg').writeAsStringSync('x' * 50);

      final id = await startScan(
        dbPath: '${tmp.path}/scan.db',
        roots: ['${tmp.path}/tree'],
      );
      expect(id, isNotEmpty);

      ApiScanSnapshot? snap;
      for (var i = 0; i < 400; i++) {
        snap = await getScanSnapshot(taskId: id);
        if (snap != null && terminal.contains(snap.status)) break;
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
      expect(snap?.status, 'completed');
      expect(snap?.filesScanned.toInt(), 4); // 含 .hidden（include_hidden = true）
      expect(snap?.bytesScanned.toInt(), 407);
      expect(snap?.dirsScanned.toInt(), 2);

      // 取消路径：小树立刻完成或取消都算到达终态。
      final id2 = await startScan(
        dbPath: '${tmp.path}/scan2.db',
        roots: ['${tmp.path}/tree'],
      );
      await cancelScan(taskId: id2);
      ApiScanSnapshot? snap2;
      for (var i = 0; i < 400; i++) {
        snap2 = await getScanSnapshot(taskId: id2);
        if (snap2 != null && terminal.contains(snap2.status)) break;
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
      expect(terminal, contains(snap2?.status));
    } finally {
      tmp.deleteSync(recursive: true);
    }
  }, skip: skip);
}
