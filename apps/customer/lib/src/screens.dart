import 'package:material_ui/material_ui.dart';

import 'api.dart';
import 'money.dart';
import 'tool_motion.dart';
import 'tabs.dart';

String friendly(Object e) =>
    e is ApiException ? e.toString() : 'No connection. Please try again.';

class SignInScreen extends StatefulWidget {
  const SignInScreen({super.key, required this.api});
  final CustomerApi api;

  @override
  State<SignInScreen> createState() => _SignInScreenState();
}

class _SignInScreenState extends State<SignInScreen> {
  final _shop = TextEditingController();
  final _phone = TextEditingController();
  final _code = TextEditingController();
  bool _codeSent = false;
  bool _busy = false;
  String? _message;

  Future<void> _run(Future<void> Function() action) async {
    setState(() {
      _busy = true;
      _message = null;
    });
    try {
      await action();
    } catch (e) {
      setState(() => _message = friendly(e));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(24),
          children: [
            const SizedBox(height: 48),
            Text(
              'My account',
              style: Theme.of(context).textTheme.headlineMedium,
            ),
            const SizedBox(height: 24),
            TextField(
              controller: _shop,
              enabled: !_codeSent,
              decoration: const InputDecoration(labelText: 'Shop code'),
            ),
            TextField(
              controller: _phone,
              enabled: !_codeSent,
              keyboardType: TextInputType.phone,
              decoration: const InputDecoration(labelText: 'Your phone number'),
            ),
            if (_codeSent)
              TextField(
                controller: _code,
                keyboardType: TextInputType.number,
                maxLength: 6,
                decoration: const InputDecoration(
                  labelText: 'Code from WhatsApp',
                ),
              ),
            if (_message != null)
              Padding(
                padding: const EdgeInsets.only(top: 12),
                child: Text(_message!),
              ),
            const SizedBox(height: 24),
            FilledButton(
              onPressed: _busy
                  ? null
                  : () => _run(() async {
                      if (!_codeSent) {
                        await widget.api.requestCode(
                          _shop.text.trim(),
                          _phone.text.trim(),
                        );
                        setState(() {
                          _codeSent = true;
                          _message =
                              'If this number is registered with the shop, '
                              'a code is on its way on WhatsApp.';
                        });
                      } else {
                        await widget.api.signIn(
                          _shop.text.trim(),
                          _phone.text.trim(),
                          _code.text.trim(),
                        );
                        if (!context.mounted) return;
                        await Navigator.of(context).pushReplacement(
                          MaterialPageRoute<void>(
                            builder: (_) => HomeScreen(api: widget.api),
                          ),
                        );
                      }
                    }),
              child: Text(_codeSent ? 'Sign in' : 'Send code'),
            ),
          ],
        ),
      ),
    );
  }
}

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, required this.api});
  final CustomerApi api;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  Statement? _statement;
  String? _error;
  int _tab = 0;

  static const _titles = ['My account', 'Bills', 'Payments', 'Orders', 'Shop'];

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final s = await widget.api.statement();
      if (mounted) {
        setState(() {
          _statement = s;
          _error = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _error = friendly(e));
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = _statement;
    final body = switch (_tab) {
      1 => BillsTab(api: widget.api),
      2 => PaymentsTab(api: widget.api),
      3 => OrdersTab(api: widget.api),
      4 => ShopTab(api: widget.api, wholesale: s?.wholesale ?? false),
      _ => _Account(
        statement: s,
        error: _error,
        onRefresh: _load,
        go: (t) => setState(() => _tab = t),
      ),
    };
    return Scaffold(
      appBar: AppBar(
        title: Text(_tab == 0 ? (s?.shopName ?? 'My account') : _titles[_tab]),
        actions: [
          IconButton(
            tooltip: 'Sign out',
            icon: const Icon(Icons.logout),
            onPressed: () async {
              await widget.api.signOut();
              if (!context.mounted) return;
              await Navigator.of(context).pushReplacement(
                MaterialPageRoute<void>(
                  builder: (_) => SignInScreen(api: widget.api),
                ),
              );
            },
          ),
        ],
      ),
      body: body,
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: (t) => setState(() => _tab = t),
        destinations: const [
          NavigationDestination(
            icon: Icon(Icons.account_balance_wallet_outlined),
            label: 'Account',
          ),
          NavigationDestination(
            icon: Icon(Icons.receipt_outlined),
            label: 'Bills',
          ),
          NavigationDestination(
            icon: Icon(Icons.payments_outlined),
            label: 'Payments',
          ),
          NavigationDestination(
            icon: Icon(Icons.local_shipping_outlined),
            label: 'Orders',
          ),
          NavigationDestination(
            icon: Icon(Icons.storefront_outlined),
            label: 'Shop',
          ),
        ],
      ),
    );
  }
}

class _Account extends StatelessWidget {
  const _Account({
    required this.statement,
    required this.error,
    required this.onRefresh,
    required this.go,
  });
  final Statement? statement;
  final String? error;
  final Future<void> Function() onRefresh;
  final void Function(int tab) go;

  static const _labels = {
    'sale': 'Purchase',
    'payment': 'Payment',
    'sales_return': 'Return',
    'write_off': 'Adjustment',
    'opening_balance': 'Opening balance',
  };

  @override
  Widget build(BuildContext context) {
    final s = statement;
    if (s == null) {
      return Center(
        child: error == null
            ? const ToolLoader()
            : Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(error!),
                  const SizedBox(height: 12),
                  OutlinedButton(
                    onPressed: onRefresh,
                    child: const Text('Try again'),
                  ),
                ],
              ),
      );
    }
    final theme = Theme.of(context);
    return RefreshIndicator(
      onRefresh: onRefresh,
      child: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text('Assalam o Alaikum, ${s.name}'),
          const SizedBox(height: 8),
          Card(
            child: Padding(
              padding: const EdgeInsets.all(20),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    s.balance > 0
                        ? 'You owe'
                        : s.balance < 0
                        ? 'Advance with the shop'
                        : 'Your account',
                  ),
                  // The amount counts up once when the account opens.
                  TweenAnimationBuilder<double>(
                    tween: Tween(begin: 0, end: s.balance.abs().toDouble()),
                    duration: MediaQuery.of(context).disableAnimations
                        ? Duration.zero
                        : const Duration(milliseconds: 700),
                    curve: Curves.easeOutCubic,
                    builder: (context, v, _) => Text(
                      s.balance == 0 ? 'All clear' : formatPaisa(v.round()),
                      semanticsLabel: s.balance == 0
                          ? 'All clear'
                          : formatPaisa(s.balance.abs()),
                      style: theme.textTheme.headlineMedium?.copyWith(
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      OutlinedButton.icon(
                        onPressed: () => go(1),
                        icon: const Icon(Icons.receipt_outlined),
                        label: const Text('Bills'),
                      ),
                      OutlinedButton.icon(
                        onPressed: () => go(2),
                        icon: const Icon(Icons.payments_outlined),
                        label: const Text('Payments'),
                      ),
                      FilledButton.icon(
                        onPressed: () => go(4),
                        icon: const Icon(Icons.add_shopping_cart),
                        label: const Text('Order'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
          for (final p in s.plans)
            Card(
              child: ListTile(
                title: Text('Installments (${p.frequency})'),
                subtitle: Text(
                  'Paid ${formatPaisa(p.paid)} of ${formatPaisa(p.financed)}'
                  '${p.overdue > 0 ? ' · overdue ${formatPaisa(p.overdue)}' : ''}',
                ),
                trailing: p.nextDue == null
                    ? const Text('Completed')
                    : Text(
                        'Next: ${formatPaisa(p.nextDue!.amount)}\n${p.nextDue!.date}',
                      ),
              ),
            ),
          const SizedBox(height: 8),
          Text('Recent activity', style: theme.textTheme.titleMedium),
          for (final e in s.entries.take(20))
            ListTile(
              dense: true,
              title: Text(_labels[e.kind] ?? e.kind),
              subtitle: Text(e.date),
              trailing: Text(formatPaisa(e.amount)),
            ),
        ],
      ),
    );
  }
}
