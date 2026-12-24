import 'package:material_ui/material_ui.dart';

import 'src/theme.dart';
import 'src/api.dart';
import 'src/screens.dart';
import 'src/secure_tokens.dart';
import 'src/tool_motion.dart';

/// API address, set at build time: --dart-define=RETAILOS_API_URL=https://...
const apiUrl = String.fromEnvironment(
  'RETAILOS_API_URL',
  defaultValue: 'http://10.0.2.2:8080',
);

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final api = CustomerApi(apiUrl, SecureTokenStore());
  runApp(App(api: api, signedIn: await api.signedIn));
}

class App extends StatelessWidget {
  const App({super.key, required this.api, required this.signedIn});

  final CustomerApi api;
  final bool signedIn;
  static const title = 'RetailOS';

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: title,
      theme: brandTheme(Brightness.light),
      darkTheme: brandTheme(Brightness.dark),
      home: ToolSplash(
        title: 'RetailOS',
        child: signedIn ? HomeScreen(api: api) : SignInScreen(api: api),
      ),
    );
  }
}
