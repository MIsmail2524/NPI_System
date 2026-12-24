import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:uuid/uuid.dart';

import 'api.dart';
import 'money.dart';
import 'tool_motion.dart';

String friendlyError(Object e) =>
    e is ApiException ? e.toString() : 'No connection. Pull down to try again.';

/// "2027-01-15T10:00:00Z" → "15 Jan 2027".
String shortDate(String iso) {
  const months = [
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'May',
    'Jun',
    'Jul',
    'Aug',
    'Sep',
    'Oct',
    'Nov',
    'Dec',
  ];
  if (iso.length < 10) return iso;
  final m = int.tryParse(iso.substring(5, 7)) ?? 1;
  return '${int.tryParse(iso.substring(8, 10)) ?? ''} ${months[(m - 1).clamp(0, 11)]} ${iso.substring(0, 4)}';
}

/// Loads a list, shows progress, errors with retry, empty text, and
/// pull-to-refresh.
class Loaded<T> extends StatefulWidget {
  const Loaded({
    super.key,
    required this.load,
    required this.empty,
    required this.item,
    this.header,
  });
  final Future<List<T>> Function() load;
  final String empty;
  final Widget Function(BuildContext, T) item;
  final Widget? header;

  @override
  State<Loaded<T>> createState() => _LoadedState<T>();
}

class _LoadedState<T> extends State<Loaded<T>> {
  late Future<List<T>> _future = widget.load();

  Future<void> _refresh() async {
    final f = widget.load();
    setState(() => _future = f);
    await f.catchError((_) => <T>[]);
  }

  @override
  void didUpdateWidget(covariant Loaded<T> old) {
    super.didUpdateWidget(old);
    if (old.load != widget.load) _future = widget.load();
  }

  @override
  Widget build(BuildContext context) {
    return RefreshIndicator(
      onRefresh: _refresh,
      child: FutureBuilder<List<T>>(
        future: _future,
        builder: (context, snap) {
          final children = <Widget>[?widget.header];
          if (snap.hasError) {
            children.add(
              Padding(
                padding: const EdgeInsets.all(24),
                child: Column(
                  children: [
                    Text(
                      friendlyError(snap.error!),
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 12),
                    OutlinedButton(
                      onPressed: _refresh,
                      child: const Text('Try again'),
                    ),
                  ],
                ),
              ),
            );
          } else if (snap.data == null) {
            children.add(
              const Padding(
                padding: EdgeInsets.all(32),
                child: Center(child: ToolLoader()),
              ),
            );
          } else if (snap.data!.isEmpty) {
            children.add(
              Padding(
                padding: const EdgeInsets.all(32),
                child: Text(widget.empty, textAlign: TextAlign.center),
              ),
            );
          } else {
            children.addAll(snap.data!.map((x) => widget.item(context, x)));
          }
          return ListView(
            physics: const AlwaysScrollableScrollPhysics(),
            padding: const EdgeInsets.fromLTRB(12, 8, 12, 96),
            children: children,
          );
        },
      ),
    );
  }
}

// ------------------------------------------------------------------ bills

class BillsTab extends StatefulWidget {
  const BillsTab({super.key, required this.api});
  final CustomerApi api;

  @override
  State<BillsTab> createState() => _BillsTabState();
}

enum _BillView { all, unpaid, old }

class _BillsTabState extends State<BillsTab> {
  _BillView _view = _BillView.all;
  String _query = '';
  // Fetched once per view; typing a search only filters on the phone.
  final Map<_BillView, Future<List<Bill>>> _cache = {};

  bool _matches(Bill b) {
    final q = _query.trim().toLowerCase();
    if (q.isEmpty) return true;
    return b.number.toLowerCase().contains(q) ||
        b.lines.any((l) => l.description.toLowerCase().contains(q));
  }

  @override
  Widget build(BuildContext context) {
    final view = _view;
    final unpaid = view == _BillView.unpaid;
    final source = _cache.putIfAbsent(
      view,
      () => view == _BillView.old
          ? widget.api.oldBills()
          : widget.api.bills(unpaidOnly: unpaid),
    );
    // Search box and filters stay put above the list, so typing keeps focus.
    final controls = Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
      child: Wrap(
        spacing: 8,
        runSpacing: 8,
        children: [
          TextField(
            decoration: const InputDecoration(
              labelText: 'Find a bill or item',
              prefixIcon: Icon(Icons.search),
            ),
            textInputAction: TextInputAction.search,
            onChanged: (v) => setState(() => _query = v),
          ),
          ChoiceChip(
            label: const Text('All bills'),
            selected: view == _BillView.all,
            onSelected: (_) => setState(() => _view = _BillView.all),
          ),
          ChoiceChip(
            label: const Text('Still owed'),
            selected: unpaid,
            onSelected: (_) => setState(() => _view = _BillView.unpaid),
          ),
          ChoiceChip(
            label: const Text('Older bills'),
            selected: view == _BillView.old,
            onSelected: (_) => setState(() => _view = _BillView.old),
          ),
          if (view == _BillView.old)
            const Text(
              'From the shop\'s old system. What you still owe is already in your balance.',
            ),
        ],
      ),
    );
    return Column(
      children: [
        controls,
        Expanded(
          child: Loaded<Bill>(
            key: ValueKey(view),
            load: () async => (await source).where(_matches).toList(),
            empty: _query.trim().isNotEmpty
                ? 'No bill matches "${_query.trim()}".'
                : switch (view) {
                    _BillView.unpaid => 'Nothing owed on any bill.',
                    _BillView.old => 'No older bills.',
                    _BillView.all => 'No bills yet.',
                  },
            item: (context, b) => Card(
              child: ExpansionTile(
                shape: const Border(),
                title: Text('Bill ${b.number}'),
                subtitle: Text(
                  '${shortDate(b.date)} · ${formatPaisa(b.total)}',
                ),
                trailing: b.old
                    ? null
                    : _OwedBadge(
                        remaining: b.remaining,
                        onAccount: b.onAccount,
                      ),
                childrenPadding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                children: [
                  for (final l in b.lines)
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            '${l.quantity} ${l.unit}  ${l.description}',
                          ),
                        ),
                        Text(formatPaisa(l.amount)),
                      ],
                    ),
                  const Divider(),
                  if (b.discount > 0) _Sum('Discount', -b.discount),
                  _Sum('Total', b.total, bold: true),
                  if (b.paidAtSale > 0) _Sum('Paid at the shop', b.paidAtSale),
                  if (b.onAccount > 0) _Sum('On your account', b.onAccount),
                  if (b.onAccount > 0 && !b.old)
                    _Sum('Still owed', b.remaining, bold: true),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _OwedBadge extends StatelessWidget {
  const _OwedBadge({required this.remaining, required this.onAccount});
  final int remaining;
  final int onAccount;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final owed = remaining > 0;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: owed ? scheme.errorContainer : scheme.secondaryContainer,
        borderRadius: BorderRadius.circular(99),
      ),
      child: Text(
        owed ? 'Owed ${formatPaisa(remaining)}' : 'Paid',
        style: TextStyle(
          fontWeight: FontWeight.w700,
          color: owed ? scheme.onErrorContainer : scheme.onSecondaryContainer,
        ),
      ),
    );
  }
}

class _Sum extends StatelessWidget {
  const _Sum(this.label, this.amount, {this.bold = false});
  final String label;
  final int amount;
  final bool bold;

  @override
  Widget build(BuildContext context) {
    final style = bold ? const TextStyle(fontWeight: FontWeight.w700) : null;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        children: [
          Expanded(child: Text(label, style: style)),
          Text(formatPaisa(amount), style: style),
        ],
      ),
    );
  }
}

// ------------------------------------------------------------------ payments

class PaymentsTab extends StatelessWidget {
  const PaymentsTab({super.key, required this.api});
  final CustomerApi api;

  @override
  Widget build(BuildContext context) {
    return Loaded<Payment>(
      load: api.payments,
      empty: 'No payments yet.',
      item: (context, p) => Card(
        child: ListTile(
          leading: Icon(
            p.method == 'bank' ? Icons.account_balance : Icons.payments,
          ),
          title: Text(
            formatPaisa(p.amount),
            style: p.reversed
                ? const TextStyle(decoration: TextDecoration.lineThrough)
                : null,
          ),
          subtitle: Text(
            [
              shortDate(p.date),
              p.method == 'bank' ? 'Bank / mobile account' : 'Cash',
              if (p.receivedBy != null) 'received by ${p.receivedBy}',
              if (p.reversed) 'cancelled by the shop',
            ].join(' · '),
          ),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ orders

const orderSteps = ['open', 'confirmed', 'dispatched', 'delivered'];

const orderLabels = {
  'open': 'Received',
  'confirmed': 'Confirmed',
  'dispatched': 'On the way',
  'delivered': 'Delivered',
  'fulfilled': 'Ready for pickup',
  'cancelled': 'Cancelled',
};

class OrdersTab extends StatelessWidget {
  const OrdersTab({super.key, required this.api});
  final CustomerApi api;

  @override
  Widget build(BuildContext context) {
    return Loaded<MyOrder>(
      load: api.orders,
      empty: 'No orders yet. Order from the Shop tab.',
      item: (context, o) => Card(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      'Order #${o.number}',
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                  ),
                  Text(
                    orderLabels[o.status] ?? o.status,
                    style: const TextStyle(fontWeight: FontWeight.w700),
                  ),
                ],
              ),
              Text(
                '${shortDate(o.createdAt)}${o.channel == 'website' ? ' · from the website' : ''}',
              ),
              if (o.status != 'cancelled' && o.status != 'fulfilled')
                OrderProgress(status: o.status),
              for (final l in o.lines)
                Text('${l.quantity} ${l.unit}  ${l.description}'),
              if (o.statusNote != null)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(
                    o.status == 'cancelled'
                        ? 'Reason: ${o.statusNote}'
                        : o.statusNote!,
                    style: const TextStyle(fontStyle: FontStyle.italic),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Received → Confirmed → On the way → Delivered, with words under each dot.
class OrderProgress extends StatelessWidget {
  const OrderProgress({super.key, required this.status});
  final String status;

  @override
  Widget build(BuildContext context) {
    final at = orderSteps.indexOf(status);
    final scheme = Theme.of(context).colorScheme;
    return Semantics(
      label: 'Order is ${orderLabels[status] ?? status}',
      child: ExcludeSemantics(
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 10),
          child: Row(
            children: [
              for (var i = 0; i < orderSteps.length; i++)
                Expanded(
                  child: Column(
                    children: [
                      Icon(
                        i <= at
                            ? Icons.check_circle
                            : Icons.radio_button_unchecked,
                        color: i <= at ? scheme.primary : scheme.outline,
                      ),
                      Text(
                        orderLabels[orderSteps[i]]!,
                        style: const TextStyle(fontSize: 12),
                        textAlign: TextAlign.center,
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ shop

class ShopTab extends StatefulWidget {
  const ShopTab({super.key, required this.api, this.wholesale = false});
  final CustomerApi api;
  final bool wholesale;

  @override
  State<ShopTab> createState() => _ShopTabState();
}

class _ShopTabState extends State<ShopTab> {
  final _search = TextEditingController();
  final Map<String, (ShopProduct, int)> _cart = {};
  String _query = '';

  int get _count => _cart.values.fold(0, (n, e) => n + e.$2);
  int get _total => _cart.values.fold(0, (n, e) => n + e.$1.price * e.$2);

  void _add(ShopProduct p, int by) {
    setState(() {
      final now = (_cart[p.id]?.$2 ?? 0) + by;
      if (now <= 0) {
        _cart.remove(p.id);
      } else {
        _cart[p.id] = (p, now.clamp(1, 100000));
      }
    });
  }

  Future<void> _checkout() async {
    final sent = await showModalBottomSheet<bool>(
      context: context,
      isScrollControlled: true,
      builder: (_) => _CartSheet(api: widget.api, cart: Map.of(_cart)),
    );
    if (sent == true && mounted) {
      setState(_cart.clear);
      unawaited(showSavedBurst(context, 'Order sent'));
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text(
            'Order sent. You will get a WhatsApp message when it is confirmed.',
          ),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        Loaded<ShopProduct>(
          key: ValueKey(_query),
          load: () => widget.api.products(query: _query),
          empty: 'Nothing found. Use "Item not listed" to ask the shop.',
          header: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                controller: _search,
                textInputAction: TextInputAction.search,
                decoration: InputDecoration(
                  labelText: 'Search items',
                  prefixIcon: const Icon(Icons.search),
                  suffixIcon: _query.isEmpty
                      ? null
                      : IconButton(
                          tooltip: 'Clear search',
                          icon: const Icon(Icons.clear),
                          onPressed: () => setState(() {
                            _search.clear();
                            _query = '';
                          }),
                        ),
                ),
                onSubmitted: (v) => setState(() => _query = v.trim()),
              ),
              if (widget.wholesale)
                const Padding(
                  padding: EdgeInsets.only(top: 8),
                  child: Text('Your wholesale prices are shown.'),
                ),
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  onPressed: () => Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => FreeOrderScreen(api: widget.api),
                    ),
                  ),
                  icon: const Icon(Icons.edit_note),
                  label: const Text('Item not listed? Write your order'),
                ),
              ),
            ],
          ),
          item: (context, p) {
            final inCart = _cart[p.id]?.$2 ?? 0;
            return Card(
              child: ListTile(
                title: Text(p.name),
                subtitle: Text(
                  '${formatPaisa(p.price)} per ${p.unit}${p.inStock ? '' : ' · out of stock'}',
                ),
                trailing: inCart == 0
                    ? FilledButton.tonal(
                        onPressed: () => _add(p, 1),
                        child: const Text('Add'),
                      )
                    : Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          IconButton(
                            tooltip: 'One less',
                            onPressed: () => _add(p, -1),
                            icon: const Icon(Icons.remove_circle_outline),
                          ),
                          Text(
                            '$inCart',
                            style: const TextStyle(fontWeight: FontWeight.w700),
                          ),
                          IconButton(
                            tooltip: 'One more',
                            onPressed: () => _add(p, 1),
                            icon: const Icon(Icons.add_circle_outline),
                          ),
                        ],
                      ),
              ),
            );
          },
        ),
        if (_cart.isNotEmpty)
          Positioned(
            left: 12,
            right: 12,
            bottom: 12,
            child: SafeArea(
              child: FilledButton.icon(
                onPressed: _checkout,
                icon: const Icon(Icons.shopping_cart_checkout),
                label: Text(
                  'Review order: $_count item(s), about ${formatPaisa(_total)}',
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class _CartSheet extends StatefulWidget {
  const _CartSheet({required this.api, required this.cart});
  final CustomerApi api;
  final Map<String, (ShopProduct, int)> cart;

  @override
  State<_CartSheet> createState() => _CartSheetState();
}

class _CartSheetState extends State<_CartSheet> {
  final _note = TextEditingController();
  // One id per order: a retry after a dropped connection is not a second order.
  final _orderId = const Uuid().v7();
  bool _busy = false;
  String? _error;

  Future<void> _send() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.api.placeOrder(
        [
          for (final (p, qty) in widget.cart.values)
            OrderItem(p.name, qty, p.unit, productId: p.id),
        ],
        note: _note.text.trim().isEmpty ? null : _note.text.trim(),
        orderId: _orderId,
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (e) {
      setState(() => _error = friendlyError(e));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final total = widget.cart.values.fold(0, (n, e) => n + e.$1.price * e.$2);
    return Padding(
      padding: EdgeInsets.fromLTRB(
        16,
        16,
        16,
        16 + MediaQuery.of(context).viewInsets.bottom,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('Your order', style: Theme.of(context).textTheme.titleLarge),
          const SizedBox(height: 8),
          for (final (p, qty) in widget.cart.values)
            Row(
              children: [
                Expanded(child: Text('$qty ${p.unit}  ${p.name}')),
                Text(formatPaisa(p.price * qty)),
              ],
            ),
          const Divider(),
          Text(
            'About ${formatPaisa(total)}. The shop confirms the final price.',
          ),
          const SizedBox(height: 8),
          TextField(
            controller: _note,
            maxLength: 500,
            decoration: const InputDecoration(
              labelText: 'Note for the shop (optional)',
              hintText: 'e.g. deliver after 4 pm',
            ),
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(
                _error!,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          FilledButton(
            onPressed: _busy ? null : _send,
            child: Text(_busy ? 'Sending…' : 'Send order'),
          ),
        ],
      ),
    );
  }
}

/// Order by typing items the list does not have.
class FreeOrderScreen extends StatefulWidget {
  const FreeOrderScreen({super.key, required this.api});
  final CustomerApi api;

  @override
  State<FreeOrderScreen> createState() => _FreeOrderScreenState();
}

class _FreeOrderScreenState extends State<FreeOrderScreen> {
  final _items = <(TextEditingController, TextEditingController)>[
    (TextEditingController(), TextEditingController(text: '1')),
  ];
  final _note = TextEditingController();
  final _orderId = const Uuid().v7();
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
        orderId: _orderId,
      );
      if (!mounted) return;
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(const SnackBar(content: Text('Order sent to the shop.')));
      Navigator.of(context).pop();
    } catch (e) {
      setState(() => _message = friendlyError(e));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Write your order')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          for (final (name, qty) in _items)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Row(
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
