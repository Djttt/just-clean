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
