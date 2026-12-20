import 'package:material_ui/material_ui.dart';

import 'store.dart';

/// Colours (light, dark or follow the phone) and text size, remembered on
/// this phone.
class Appearance extends ChangeNotifier {
  ThemeMode mode = ThemeMode.system;
  double textScale = 1.0;

  static final sizes = {1.0: 'Normal', 1.2: 'Large', 1.4: 'Extra large'};

  Future<void> load(Store store) async {
    mode = switch (await store.getMeta('ui.theme')) {
      'light' => ThemeMode.light,
      'dark' => ThemeMode.dark,
      _ => ThemeMode.system,
    };
    textScale = double.tryParse(await store.getMeta('ui.text') ?? '') ?? 1.0;
    if (!sizes.containsKey(textScale)) textScale = 1.0;
    notifyListeners();
  }

  Future<void> set(Store store, {ThemeMode? mode, double? textScale}) async {
    if (mode != null) {
      this.mode = mode;
      await store.setMeta('ui.theme', mode.name);
    }
    if (textScale != null) {
      this.textScale = textScale;
      await store.setMeta('ui.text', '$textScale');
    }
    notifyListeners();
  }
}

/// Bottom sheet to change colours and text size.
class DisplaySheet extends StatelessWidget {
  const DisplaySheet({
    super.key,
    required this.appearance,
    required this.store,
  });
  final Appearance appearance;
  final Store store;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: appearance,
      builder: (context, _) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('Display', style: Theme.of(context).textTheme.titleLarge),
            const SizedBox(height: 12),
            const Text('Colours'),
            const SizedBox(height: 6),
            SegmentedButton<ThemeMode>(
              segments: const [
                ButtonSegment(value: ThemeMode.light, label: Text('Light')),
                ButtonSegment(value: ThemeMode.dark, label: Text('Dark')),
                ButtonSegment(value: ThemeMode.system, label: Text('Auto')),
              ],
              selected: {appearance.mode},
              onSelectionChanged: (v) => appearance.set(store, mode: v.first),
            ),
            const SizedBox(height: 16),
            const Text('Text size'),
            const SizedBox(height: 6),
            SegmentedButton<double>(
              segments: [
                for (final e in Appearance.sizes.entries)
                  ButtonSegment(value: e.key, label: Text(e.value)),
              ],
              selected: {appearance.textScale},
              onSelectionChanged: (v) =>
                  appearance.set(store, textScale: v.first),
            ),
          ],
        ),
      ),
    );
  }
}

/// Makes the appearance settings reachable from any screen.
class AppearanceScope extends InheritedWidget {
  const AppearanceScope({
    super.key,
    required this.appearance,
    required super.child,
  });
  final Appearance appearance;

  static Appearance of(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<AppearanceScope>()
          ?.appearance ??
      Appearance();

  @override
  bool updateShouldNotify(AppearanceScope old) => appearance != old.appearance;
}

/// App-bar button that opens the display settings.
class DisplayButton extends StatelessWidget {
  const DisplayButton({super.key, required this.store});
  final Store store;

  @override
  Widget build(BuildContext context) => IconButton(
    tooltip: 'Display: colours and text size',
    icon: const Icon(Icons.text_fields),
    onPressed: () => showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      builder: (_) =>
          DisplaySheet(appearance: AppearanceScope.of(context), store: store),
    ),
  );
}
