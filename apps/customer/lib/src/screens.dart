import 'package:material_ui/material_ui.dart';

import 'api.dart';
import 'money.dart';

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

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final s = await widget.api.statement();
      if (mounted) setState(() => _statement = s);
    } catch (e) {
      if (mounted) setState(() => _error = friendly(e));
    }
  }

  static const _labels = {
    'sale': 'Purchase',
    'payment': 'Payment',
    'sales_return': 'Return',
    'write_off': 'Adjustment',
    'opening_balance': 'Opening balance',
  };

  @override
  Widget build(BuildContext context) {
    final s = _statement;
    return Scaffold(
      appBar: AppBar(
        title: Text(s?.shopName ?? ''),
        actions: [
          IconButton(
            tooltip: 'My orders',
            icon: const Icon(Icons.receipt_long),
            onPressed: () => Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (_) => OrdersScreen(api: widget.api),
              ),
            ),
          ),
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
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () async {
          await Navigator.of(context).push(
            MaterialPageRoute<void>(
              builder: (_) => NewOrderScreen(api: widget.api),
            ),
          );
        },
        icon: const Icon(Icons.add_shopping_cart),
        label: const Text('Order'),
      ),
      body: _error != null
          ? Center(child: Text(_error!))
          : s == null
          ? const Center(child: CircularProgressIndicator())
          : RefreshIndicator(
              onRefresh: _load,
              child: ListView(
                padding: const EdgeInsets.all(16),
                children: [
                  Text('Assalam o Alaikum, ${s.name}'),
                  const SizedBox(height: 8),
                  Text(
                    s.balance >= 0
                        ? 'You owe ${formatPaisa(s.balance)}'
                        : 'Advance with the shop: ${formatPaisa(-s.balance)}',
                    style: Theme.of(context).textTheme.headlineSmall,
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
                  const Divider(height: 32),
                  for (final e in s.entries)
                    ListTile(
                      dense: true,
                      title: Text(_labels[e.kind] ?? e.kind),
                      subtitle: Text(e.date),
                      trailing: Text(formatPaisa(e.amount)),
                    ),
                ],
              ),
            ),
    );
  }
}

class NewOrderScreen extends StatefulWidget {
  const NewOrderScreen({super.key, required this.api});
  final CustomerApi api;

  @override
  State<NewOrderScreen> createState() => _NewOrderScreenState();
}

class _NewOrderScreenState extends State<NewOrderScreen> {
  final _items = <(TextEditingController, TextEditingController)>[
    (TextEditingController(), TextEditingController(text: '1')),
  ];
  final _note = TextEditingController();
  String? _message;
  bool _busy = false;

  Future<void> _send() async {
    final items = <OrderItem>[];
    for (final (name, qty) in _items) {
      final q = int.tryParse(qty.text.trim());
      if (name.text.trim().isEmpty) continue;
      if (q == null || q <= 0) {
        setState(() => _message = 'Quantity must be a whole number.');
        return;
      }
      items.add(OrderItem(name.text.trim(), q, 'pc'));
    }
    if (items.isEmpty) {
      setState(() => _message = 'Add at least one item.');
      return;
    }
    setState(() => _busy = true);
    try {
      await widget.api.placeOrder(
        items,
        note: _note.text.trim().isEmpty ? null : _note.text.trim(),
      );
      if (!mounted) return;
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(const SnackBar(content: Text('Order sent to the shop.')));
      Navigator.of(context).pop();
    } catch (e) {
      setState(() => _message = friendly(e));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('New order')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          for (final (name, qty) in _items)
            Row(
              children: [
                Expanded(
                  flex: 3,
                  child: TextField(
                    controller: name,
                    decoration: const InputDecoration(labelText: 'Item'),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: TextField(
                    controller: qty,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(labelText: 'Qty'),
                  ),
                ),
              ],
            ),
          TextButton.icon(
            onPressed: () => setState(
              () => _items.add((
                TextEditingController(),
                TextEditingController(text: '1'),
              )),
            ),
            icon: const Icon(Icons.add),
            label: const Text('Add item'),
          ),
          TextField(
            controller: _note,
            decoration: const InputDecoration(labelText: 'Note for the shop'),
          ),
          if (_message != null)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: Text(_message!),
            ),
          const SizedBox(height: 16),
          FilledButton(
            onPressed: _busy ? null : _send,
            child: const Text('Send order'),
          ),
        ],
      ),
    );
  }
}

class OrdersScreen extends StatelessWidget {
  const OrdersScreen({super.key, required this.api});
  final CustomerApi api;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('My orders')),
      body: FutureBuilder<List<MyOrder>>(
        future: api.orders(),
        builder: (context, snap) {
          if (snap.hasError) return Center(child: Text(friendly(snap.error!)));
          final orders = snap.data;
          if (orders == null) {
            return const Center(child: CircularProgressIndicator());
          }
          if (orders.isEmpty) {
            return const Center(child: Text('No orders yet.'));
          }
          return ListView(
            children: [
              for (final o in orders)
                ListTile(
                  title: Text('Order #${o.number}'),
                  subtitle: Text(o.createdAt.substring(0, 10)),
                  trailing: Text(o.status),
                ),
            ],
          );
        },
      ),
    );
  }
}
