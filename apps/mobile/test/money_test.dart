import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_recovery/src/money.dart';

void main() {
  test('parses rupees exactly, without doubles', () {
    expect(parseRupees('1234'), 123400);
    expect(parseRupees('1,234.5'), 123450);
    expect(parseRupees('0.29'), 29);
    expect(parseRupees('4.35'), 435);
    for (final bad in ['', '-5', '1.234', 'abc', '1e3']) {
      expect(parseRupees(bad), isNull, reason: bad);
    }
  });

  test('formats paisa', () {
    expect(formatPaisa(123450), 'Rs 1,234.50');
    expect(formatPaisa(-1500), '-Rs 15.00');
    expect(formatPaisa(5), 'Rs 0.05');
    expect(formatPaisa(100000000), 'Rs 1,000,000.00');
  });

  test('editable rupee text round-trips', () {
    expect(rupeeText(123450), '1234.50');
    expect(rupeeText(5), '0.05');
    expect(parseRupees(rupeeText(900000)), 900000);
  });

  test('phone numbers are grouped for reading', () {
    expect(formatPhone('03001234567'), '0300 1234567');
    expect(formatPhone('+923001234567'), '+92 300 1234567');
    expect(formatPhone('021-34567890'), '021-34567890');
  });
}
