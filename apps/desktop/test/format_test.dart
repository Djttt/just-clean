import 'package:flutter_test/flutter_test.dart';
import 'package:spacepilot_desktop/shared/utils/format.dart';

void main() {
  test('formatBytes picks binary units', () {
    expect(formatBytes(0), '0 B');
    expect(formatBytes(1023), '1023 B');
    expect(formatBytes(1024), '1.0 KiB');
    expect(formatBytes(1536), '1.5 KiB');
    expect(formatBytes(3 << 30), '3.0 GiB');
    expect(formatBytes(5 << 40), '5.0 TiB');
  });

  test('formatFraction rounds percent', () {
    expect(formatFraction(0.0), '0%');
    expect(formatFraction(0.423), '42%');
    expect(formatFraction(1.0), '100%');
  });

  test('formatDateTime renders local wall clock', () {
    final ms = DateTime(2026, 12, 2, 21, 5).millisecondsSinceEpoch;
    expect(formatDateTime(ms), '2026-12-02 21:05');
  });
}
