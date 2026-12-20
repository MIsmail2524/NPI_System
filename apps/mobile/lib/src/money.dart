// Money is always an integer number of paisa. Typed rupee text is parsed as a
// string, never through doubles (docs/MONEY.md).

final _rupees = RegExp(r'^(\d{1,13})(?:\.(\d{0,2}))?$');

/// "1,234.5" → 123450. Returns null for invalid input.
int? parseRupees(String input) {
  final match = _rupees.firstMatch(input.trim().replaceAll(',', ''));
  if (match == null) return null;
  final rupees = int.parse(match.group(1)!);
  final paisa = int.parse((match.group(2) ?? '').padRight(2, '0'));
  return rupees * 100 + paisa;
}

/// 123450 → "Rs 1,234.50".
String formatPaisa(int paisa) {
  final sign = paisa < 0 ? '-' : '';
  final abs = paisa.abs();
  final whole = (abs ~/ 100).toString();
  final grouped = StringBuffer();
  for (var i = 0; i < whole.length; i++) {
    if (i > 0 && (whole.length - i) % 3 == 0) grouped.write(',');
    grouped.write(whole[i]);
  }
  final rest = (abs % 100).toString().padLeft(2, '0');
  return '${sign}Rs $grouped.$rest';
}

/// 123450 → "1234.50", for editable amount boxes.
String rupeeText(int paisa) {
  final sign = paisa < 0 ? '-' : '';
  final abs = paisa.abs();
  return '$sign${abs ~/ 100}.${(abs % 100).toString().padLeft(2, '0')}';
}

/// "03001234567" → "0300 1234567"; "+923001234567" → "+92 300 1234567".
/// Grouped digits are easier to read and compare; others are unchanged.
String formatPhone(String phone) {
  final d = phone.replaceAll(RegExp(r'[\s-]'), '');
  if (RegExp(r'^03\d{9}$').hasMatch(d)) {
    return '${d.substring(0, 4)} ${d.substring(4)}';
  }
  if (RegExp(r'^\+923\d{9}$').hasMatch(d)) {
    return '+92 ${d.substring(3, 6)} ${d.substring(6)}';
  }
  return phone;
}
