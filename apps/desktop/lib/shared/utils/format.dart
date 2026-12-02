/// 人类可读的字节数（二进制单位），与 Rust 端 `human_size` 行为一致。
String formatBytes(int bytes, {int fractionDigits = 1}) {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
  double value = bytes.toDouble();
  var unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  if (unit == 0) return '$bytes B';
  return '${value.toStringAsFixed(fractionDigits)} ${units[unit]}';
}

/// 0.0–1.0 的比例 → "42%"。
String formatFraction(double fraction) => '${(fraction * 100).round()}%';

String _two(int n) => n.toString().padLeft(2, '0');

/// 毫秒时间戳 → `2026-12-02 21:05`（本地时区）。
String formatDateTime(int millisecondsSinceEpoch) {
  final dt = DateTime.fromMillisecondsSinceEpoch(millisecondsSinceEpoch);
  return '${dt.year}-${_two(dt.month)}-${_two(dt.day)} ${_two(dt.hour)}:${_two(dt.minute)}';
}
