import 'package:flutter_test/flutter_test.dart';

import 'package:npi_customer/main.dart';

void main() {
  testWidgets('shows the app title', (tester) async {
    await tester.pumpWidget(const App());
    expect(find.text(App.title), findsOneWidget);
  });
}
