import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_customer/main.dart';
import 'package:retailos_customer/src/api.dart';

void main() {
  testWidgets('signed-out users see the sign-in screen', (tester) async {
    await tester.pumpWidget(
      App(
        api: CustomerApi('http://localhost', MemoryTokenStore()),
        signedIn: false,
      ),
    );
    expect(find.text('My account'), findsOneWidget);
    expect(find.text('Send code'), findsOneWidget);
  });
}
