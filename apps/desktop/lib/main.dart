import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'app.dart';
import 'src/rust/frb_generated.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // 加载 Rust cdylib（Linux/macOS 经链接器解析，Windows 打开同名 dll）。
  await RustLib.init();
  runApp(const ProviderScope(child: SpacePilotApp()));
}
