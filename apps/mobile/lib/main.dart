import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;
import 'package:sqflite/sqflite.dart';

import 'src/api.dart';
import 'src/appearance.dart';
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
  final appearance = Appearance();
  await appearance.load(store);
  runApp(App(recovery: recovery, appearance: appearance));
}

class App extends StatelessWidget {
  const App({super.key, required this.recovery, Appearance? appearance})
    : _appearance = appearance; // ignore: prefer_initializing_formals

  final Recovery recovery;
  final Appearance? _appearance;
  static const title = 'RetailOS Recovery';

  @override
  Widget build(BuildContext context) {
    final appearance = _appearance ?? Appearance();
    return AppearanceScope(
      appearance: appearance,
      child: ListenableBuilder(
        listenable: appearance,
        builder: (context, _) => MaterialApp(
          title: title,
          themeMode: appearance.mode,
          theme: ThemeData(colorSchemeSeed: const Color(0xFF1F6F5C)),
          darkTheme: ThemeData(
            colorSchemeSeed: const Color(0xFF1F6F5C),
            brightness: Brightness.dark,
            scaffoldBackgroundColor: const Color(0xFF0E0E0D),
          ),
          // The phone's own text size and the app setting both apply.
          builder: (context, child) {
            final media = MediaQuery.of(context);
            return MediaQuery(
              data: media.copyWith(
                textScaler: TextScaler.linear(
                  (media.textScaler.scale(1) * appearance.textScale).clamp(
                    1.0,
                    2.0,
                  ),
                ),
              ),
              child: child!,
            );
          },
          home: LoginScreen(recovery: recovery),
        ),
      ),
    );
  }
}
