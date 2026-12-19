import 'package:material_ui/material_ui.dart';

void main() {
  runApp(const App());
}

/// Root widget. Real screens arrive in later phases (see docs/plan/ROADMAP.md).
class App extends StatelessWidget {
  const App({super.key});

  static const title = 'NPI Customer';

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: title,
      theme: ThemeData(colorSchemeSeed: const Color(0xFF1F6F5C)),
      darkTheme: ThemeData(
        colorSchemeSeed: const Color(0xFF1F6F5C),
        brightness: Brightness.dark,
      ),
      home: const Scaffold(
        body: Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(title, style: TextStyle(fontSize: 24)),
              SizedBox(height: 8),
              Text('Customer statements and orders'),
            ],
          ),
        ),
      ),
    );
  }
}
