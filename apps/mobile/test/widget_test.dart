import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_recovery/main.dart';
import 'package:material_ui/material_ui.dart';
import 'package:retailos_recovery/src/api.dart';
import 'package:retailos_recovery/src/screens.dart';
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

  testWidgets('collect sheet returns the amount and cash or bank', (
    tester,
  ) async {
    (int, bool)? result;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            body: TextButton(
              onPressed: () async {
                result = await showModalBottomSheet<(int, bool)>(
                  context: context,
                  isScrollControlled: true,
                  builder: (_) => const CollectSheet(balance: 900000),
                );
              },
              child: const Text('open'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Full Rs 9,000.00'));
    await tester.tap(find.text('Bank / JazzCash'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save Rs 9,000.00 bank'));
    await tester.pumpAndSettle();
    expect(result, (900000, true));
  });

  // Older users: double text size and dark colours must not overflow.
  Widget big(Widget child) => MaterialApp(
    themeMode: ThemeMode.dark,
    darkTheme: ThemeData(brightness: Brightness.dark),
    builder: (context, c) => MediaQuery(
      data: MediaQuery.of(context)
          .copyWith(textScaler: const TextScaler.linear(2)),
      child: c!,
    ),
    home: child,
  );

  testWidgets('collect sheet works at double text size', (tester) async {
    tester.view.physicalSize = const Size(720, 1520);
    tester.view.devicePixelRatio = 2;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      big(
        const Scaffold(
          body: SingleChildScrollView(child: CollectSheet(balance: 500000)),
        ),
      ),
    );
    await tester.enterText(find.byType(TextField), '6000');
    await tester.pump();
    expect(find.textContaining('More than they owe'), findsOneWidget);
    expect(find.text('Save Rs 6,000.00 cash'), findsOneWidget);
  });

  testWidgets('login fits at double text size', (tester) async {
    tester.view.physicalSize = const Size(720, 1520);
    tester.view.devicePixelRatio = 2;
    addTearDown(tester.view.reset);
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
    await tester.pumpWidget(big(LoginScreen(recovery: recovery)));
    await tester.pump();
    expect(find.text('Sign in'), findsOneWidget);
  });
}
