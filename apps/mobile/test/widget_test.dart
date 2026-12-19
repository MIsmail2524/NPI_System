import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_recovery/main.dart';
import 'package:retailos_recovery/src/api.dart';
import 'package:retailos_recovery/src/store.dart';
import 'package:retailos_recovery/src/sync.dart';
import 'package:sqflite_common_ffi/sqflite_ffi.dart';

void main() {
  testWidgets('shows the login screen', (tester) async {
    sqfliteFfiInit();
    final store = await tester.runAsync(
      () => Store.open(
        databaseFactoryFfi,
        inMemoryDatabasePath,
        singleInstance: false,
      ),
    );
    final recovery = Recovery(
      store!,
      Api('http://localhost', MemoryTokenStore()),
    );
    await tester.pumpWidget(App(recovery: recovery));
    expect(find.text('RetailOS Recovery'), findsOneWidget);
    expect(find.text('Sign in'), findsOneWidget);
  });
}
