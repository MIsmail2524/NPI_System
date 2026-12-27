import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_customer/src/api.dart';

void main() {
  test('server words are shown without the technical prefix', () {
    expect(
      ApiException(
        409,
        'conflict',
        'conflict: an order that is delivered cannot become cancelled',
      ).toString(),
      'An order that is delivered cannot become cancelled',
    );
    expect(
      ApiException(
        400,
        'bad_request',
        'invalid request: amount must be above zero',
      ).toString(),
      'Amount must be above zero',
    );
  });
  test('plain words when the server gave none', () {
    expect(
      ApiException(500, 'internal', 'internal error').toString(),
      contains('server has a problem'),
    );
    expect(
      ApiException(429, 'too_many_requests').toString(),
      contains('Too many tries'),
    );
    expect(
      ApiException(404, 'not_found', 'not found').toString(),
      contains('Not found'),
    );
    expect(ApiException(418, 'teapot').toString(), isNot(contains('teapot')));
  });
}
