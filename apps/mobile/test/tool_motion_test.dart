import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:retailos_recovery/src/tool_motion.dart';

void main() {
  testWidgets('opening scene plays over the app, then leaves', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: ToolSplash(title: 'Shop\nApp', child: Text('signed out')),
      ),
    );
    expect(find.text('Shop\nApp'), findsOneWidget);
    expect(find.text('signed out'), findsOneWidget); // built underneath
    await tester.pump(const Duration(milliseconds: 2700));
    await tester.pump();
    expect(find.text('Shop\nApp'), findsNothing);
    expect(find.text('signed out'), findsOneWidget);
  });

  testWidgets('a tap skips the opening scene', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: ToolSplash(title: 'Shop', child: Text('home')),
      ),
    );
    await tester.tap(find.text('Shop'));
    await tester.pump();
    expect(find.text('Shop'), findsNothing);
  });

  testWidgets('no opening scene when the phone asks for less motion', (
    tester,
  ) async {
    await tester.pumpWidget(
      const MediaQuery(
        data: MediaQueryData(disableAnimations: true),
        child: MaterialApp(
          home: ToolSplash(title: 'Shop', child: Text('home')),
        ),
      ),
    );
    expect(find.text('Shop'), findsNothing);
  });

  testWidgets('wrench loader and saved burst', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Builder(
            builder: (context) => Column(
              children: [
                const ToolLoader(label: 'Loading today'),
                TextButton(
                  onPressed: () => showSavedBurst(context, 'Saved Rs 500.00'),
                  child: const Text('save'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    expect(find.text('Loading today'), findsOneWidget);
    await tester.tap(find.text('save'));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Saved Rs 500.00'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 1200));
    expect(find.text('Saved Rs 500.00'), findsNothing);
  });
}
