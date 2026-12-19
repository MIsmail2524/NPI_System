import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;
import 'package:sqflite/sqflite.dart';

import 'src/api.dart';
import 'src/location.dart';
import 'src/screens.dart';
import 'src/secure_tokens.dart';
import 'src/store.dart';
import 'src/sync.dart';

/// API address, set at build time: --dart-define=RETAILOS_API_URL=https://...
const apiUrl = String.fromEnvironment(
  'RETAILOS_API_URL',
  defaultValue: 'http://10.0.2.2:8080',
);

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final store = await Store.open(
    databaseFactory,
    p.join(await getDatabasesPath(), 'retailos_recovery.db'),
  );
  final recovery = Recovery(
    store,
    Api(apiUrl, SecureTokenStore()),
    locator: DeviceLocator(),
  );
  runApp(App(recovery: recovery));
}

class App extends StatelessWidget {
  const App({super.key, required this.recovery});

  final Recovery recovery;
  static const title = 'RetailOS Recovery';

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: title,
      theme: ThemeData(colorSchemeSeed: const Color(0xFF1F6F5C)),
      darkTheme: ThemeData(
        colorSchemeSeed: const Color(0xFF1F6F5C),
        brightness: Brightness.dark,
      ),
      home: LoginScreen(recovery: recovery),
    );
  }
}
