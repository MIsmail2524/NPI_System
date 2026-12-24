import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:retailos_customer/src/tool_motion.dart';

void main() {
  double opacityOf(WidgetTester tester, Finder f) => tester
      .widgetList<Opacity>(find.ancestor(of: f, matching: find.byType(Opacity)))
      .fold(1.0, (v, o) => v * o.opacity);

  testWidgets('tape close-up and fly-in first, then sign-in rises in', (
    tester,
  ) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: ToolSplash(title: 'Shop', child: Text('sign in')),
      ),
    );
    // Built underneath but hidden while the scene plays.
    expect(find.text('sign in'), findsOneWidget);
    expect(opacityOf(tester, find.text('sign in')), 0);
    expect(find.bySemanticsLabel('Shop is loading'), findsOneWidget);
    // Every stage of the scene paints without errors.
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 450));
    }
    await tester.pump(const Duration(milliseconds: 600));
    expect(find.bySemanticsLabel('Shop is loading'), findsNothing);
    expect(opacityOf(tester, find.text('sign in')), 1);
  });

  testWidgets('a tap skips straight to sign-in', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: ToolSplash(title: 'Shop', child: Text('sign in')),
      ),
    );
    await tester.tapAt(const Offset(200, 300));
    await tester.pump();
    expect(find.bySemanticsLabel('Shop is loading'), findsNothing);
    await tester.pump(const Duration(milliseconds: 600));
    expect(opacityOf(tester, find.text('sign in')), 1);
  });

  testWidgets('no scene when the phone asks for less motion', (tester) async {
    await tester.pumpWidget(
      const MediaQuery(
        data: MediaQueryData(disableAnimations: true),
        child: MaterialApp(
          home: ToolSplash(title: 'Shop', child: Text('sign in')),
        ),
      ),
    );
    await tester.pump();
    expect(find.bySemanticsLabel('Shop is loading'), findsNothing);
    expect(opacityOf(tester, find.text('sign in')), 1);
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
