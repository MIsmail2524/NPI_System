import 'package:material_ui/material_ui.dart';

import 'api.dart';
import 'appearance.dart';
import 'money.dart';
import 'store.dart';
import 'sync.dart';
import 'wire.dart';

String _friendly(Object e) => switch (e) {
  ApiException(status: 401) => 'Wrong shop code, phone or password.',
  ApiException(code: 'device_revoked') =>
    'This phone has been blocked by the owner.',
  NotLoggedIn() => 'Please log in again.',
  ApiException() => e.toString(),
  _ => 'No connection. Your work is saved on the phone and will sync later.',
};

class LoginScreen extends StatefulWidget {
  const LoginScreen({super.key, required this.recovery});
  final Recovery recovery;

  @override
  State<LoginScreen> createState() => _LoginScreenState();
}

class _LoginScreenState extends State<LoginScreen> {
  final _shop = TextEditingController();
  final _phone = TextEditingController();
  final _password = TextEditingController();
  String? _error;
  bool _busy = false;
  String? _rememberedName;

  @override
  void initState() {
    super.initState();
    _remembered();
  }

  /// The phone remembers the shop and the agent, so only the password is typed.
  Future<void> _remembered() async {
    final store = widget.recovery.store;
    final shop = await store.getMeta('login.shop');
    final phone = await store.getMeta('login.phone');
    final name = await store.getMeta('login.name');
    if (!mounted || shop == null || phone == null) return;
    setState(() {
      _shop.text = shop;
      _phone.text = phone;
      _rememberedName = name;
    });
  }

  Future<void> _login() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final session = await widget.recovery.login(
        _shop.text.trim(),
        _phone.text.trim(),
        _password.text,
      );
      final store = widget.recovery.store;
      await store.setMeta('login.shop', _shop.text.trim());
      await store.setMeta('login.phone', _phone.text.trim());
      await store.setMeta('login.name', session.userName);
      if (!mounted) return;
      await Navigator.of(context).pushReplacement(
        MaterialPageRoute<void>(
          builder: (_) =>
              HomeShell(recovery: widget.recovery, role: session.role),
        ),
      );
    } catch (e) {
      setState(() => _error = _friendly(e));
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
              'RetailOS Recovery',
              style: Theme.of(context).textTheme.headlineMedium,
            ),
            const SizedBox(height: 24),
            if (_rememberedName != null)
              Card(
                child: ListTile(
                  leading: const Icon(Icons.person),
                  title: Text(_rememberedName!),
                  subtitle: Text('Shop ${_shop.text} · ${_phone.text}'),
                  trailing: TextButton(
                    onPressed: () => setState(() {
                      _rememberedName = null;
                      _phone.clear();
                    }),
                    child: const Text('Not you?'),
                  ),
                ),
              )
            else ...[
              TextField(
                controller: _shop,
                decoration: const InputDecoration(labelText: 'Shop code'),
              ),
              TextField(
                controller: _phone,
                keyboardType: TextInputType.phone,
                decoration: const InputDecoration(
                  labelText: 'Your phone number',
                ),
              ),
            ],
            TextField(
              controller: _password,
              obscureText: true,
              autofocus: _rememberedName != null,
              decoration: const InputDecoration(labelText: 'Password'),
              onSubmitted: (_) => _busy ? null : _login(),
            ),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 12),
                child: Text(
                  _error!,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            const SizedBox(height: 24),
            SizedBox(
              height: 56,
              child: FilledButton(
                onPressed: _busy ? null : _login,
                child: Text(
                  _busy ? 'Signing in…' : 'Sign in',
                  style: const TextStyle(fontSize: 18),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Bottom navigation: Today first (the agent's route), then customers and
/// promises; owners and managers also get the dashboard.
class HomeShell extends StatefulWidget {
  const HomeShell({super.key, required this.recovery, this.role = 'agent'});
  final Recovery recovery;
  final String role;

  @override
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  int _tab = 0;

  bool get _manager => widget.role == 'owner' || widget.role == 'manager';

  @override
  Widget build(BuildContext context) {
    final pages = <Widget>[
      TodayScreen(recovery: widget.recovery),
      CustomersScreen(recovery: widget.recovery, role: widget.role),
      PromisesScreen(recovery: widget.recovery),
      if (_manager) DashboardScreen(recovery: widget.recovery),
    ];
    return Scaffold(
      body: IndexedStack(index: _tab, children: pages),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: (i) => setState(() => _tab = i),
        destinations: [
          const NavigationDestination(
            icon: Icon(Icons.today_outlined),
            selectedIcon: Icon(Icons.today),
            label: 'Today',
          ),
          const NavigationDestination(
            icon: Icon(Icons.people_outline),
            selectedIcon: Icon(Icons.people),
            label: 'Customers',
          ),
          const NavigationDestination(
            icon: Icon(Icons.event_note_outlined),
            selectedIcon: Icon(Icons.event_note),
            label: 'Promises',
          ),
          if (_manager)
            const NavigationDestination(
              icon: Icon(Icons.dashboard_outlined),
              selectedIcon: Icon(Icons.dashboard),
              label: 'Dashboard',
            ),
        ],
      ),
    );
  }
}

class CustomersScreen extends StatefulWidget {
  const CustomersScreen({
    super.key,
    required this.recovery,
    this.role = 'agent',
  });
  final Recovery recovery;
  final String role;

  @override
  State<CustomersScreen> createState() => _CustomersScreenState();
}

class _CustomersScreenState extends State<CustomersScreen> {
  List<CustomerRow> _rows = [];
  String _query = '';
  int _pending = 0;
  String? _message;
  bool _syncing = false;

  Store get _store => widget.recovery.store;

  @override
  void initState() {
    super.initState();
    _sync();
  }

  Future<void> _reload() async {
    final rows = await _store.customers(query: _query);
    final pending = await _store.pendingCount();
    if (mounted) {
      setState(() {
        _rows = rows;
        _pending = pending;
      });
    }
  }

  Future<void> _sync() async {
    setState(() => _syncing = true);
    try {
      final r = await widget.recovery.sync();
      _message = r.rejected > 0
          ? '${r.rejected} item(s) refused by the shop — see the list.'
          : 'Up to date.';
    } catch (e) {
      _message = _friendly(e);
    }
    _syncing = false;
    await _reload();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('My customers'),
        actions: [
          if (_pending > 0)
            Center(
              child: Padding(
                padding: const EdgeInsets.only(right: 8),
                child: Text('$_pending to send'),
              ),
            ),
          DisplayButton(store: widget.recovery.store),
          IconButton(
            tooltip: 'Sync now',
            onPressed: _syncing ? null : _sync,
            icon: _syncing
                ? const SizedBox(
                    width: 20,
                    height: 20,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                : const Icon(Icons.sync),
          ),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _sync,
        child: ListView(
          children: [
            Padding(
              padding: const EdgeInsets.all(12),
              child: TextField(
                decoration: const InputDecoration(
                  prefixIcon: Icon(Icons.search),
                  hintText: 'Search name, phone or area',
                ),
                onChanged: (v) {
                  _query = v;
                  _reload();
                },
              ),
            ),
            if (_message != null)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Text(_message!),
              ),
            for (final c in _rows)
              ListTile(
                leading: Initials(name: c.name),
                title: Text(c.name),
                subtitle: Text(
                  [
                    if (c.phone != null) formatPhone(c.phone!),
                    c.area,
                  ].whereType<String>().join(' · '),
                ),
                trailing: Text(
                  formatPaisa(c.balance),
                  style: TextStyle(
                    fontWeight: FontWeight.w600,
                    color: c.balance > 0
                        ? Theme.of(context).colorScheme.error
                        : null,
                  ),
                ),
                onTap: () async {
                  await Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => CustomerScreen(
                        recovery: widget.recovery,
                        customerId: c.id,
                      ),
                    ),
                  );
                  await _reload();
                },
              ),
            if (_rows.isEmpty)
              const Padding(
                padding: EdgeInsets.all(24),
                child: Text('No customers yet. Pull down to sync.'),
              ),
          ],
        ),
      ),
    );
  }
}

class CustomerScreen extends StatefulWidget {
  const CustomerScreen({
    super.key,
    required this.recovery,
    required this.customerId,
  });
  final Recovery recovery;
  final String customerId;

  @override
  State<CustomerScreen> createState() => _CustomerScreenState();
}

class _CustomerScreenState extends State<CustomerScreen> {
  CustomerRow? _customer;
  List<StatementLine> _lines = [];

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final store = widget.recovery.store;
    final c = await store.customer(widget.customerId);
    final lines = await store.statement(widget.customerId);
    if (mounted) {
      setState(() {
        _customer = c;
        _lines = lines;
      });
    }
  }

  Future<void> _collect() async {
    final c = _customer;
    if (c == null) return;
    final result = await showModalBottomSheet<(int, bool)>(
      context: context,
      isScrollControlled: true,
      showDragHandle: true,
      builder: (_) => CollectSheet(balance: c.balance),
    );
    if (result == null) return;
    final (amount, bank) = result;
    await widget.recovery.collectPayment(widget.customerId, amount, bank: bank);
    _snack(
      'Saved ${formatPaisa(amount)}${bank ? ' (bank)' : ''}. '
      'It will sync automatically.',
    );
    await _load();
  }

  Future<void> _visit(VisitOutcome outcome) async {
    DateTime? date;
    if (outcome == VisitOutcome.promise) {
      date = await showDatePicker(
        context: context,
        firstDate: DateTime.now(),
        lastDate: DateTime.now().add(const Duration(days: 90)),
      );
      if (date == null) return;
    }
    await widget.recovery.recordVisit(
      widget.customerId,
      outcome,
      promiseDate: date,
    );
    _snack('Visit saved.');
    await _load();
  }

  void _snack(String text) {
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
    }
  }

  static const _labels = {
    'bill': 'Bill',
    'payment': 'Payment',
    'installment_sale': 'Installment sale',
    'installment_payment': 'Installment payment',
    'visit': 'Visit',
  };

  @override
  Widget build(BuildContext context) {
    final c = _customer;
    return Scaffold(
      appBar: AppBar(title: Text(c?.name ?? '')),
      // The main action sits at the bottom, where the thumb reaches it.
      bottomNavigationBar: c == null
          ? null
          : SafeArea(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
                child: SizedBox(
                  height: 60,
                  child: FilledButton.icon(
                    onPressed: _collect,
                    icon: const Icon(Icons.payments, size: 28),
                    label: const Text(
                      'Collect payment',
                      style: TextStyle(fontSize: 18),
                    ),
                  ),
                ),
              ),
            ),
      body: c == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          c.balance > 0
                              ? 'Owes'
                              : (c.balance < 0 ? 'Advance' : 'Nothing owed'),
                          style: Theme.of(context).textTheme.labelLarge,
                        ),
                        Text(
                          formatPaisa(c.balance.abs()),
                          style: Theme.of(context).textTheme.headlineMedium
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                        if (c.phone != null || c.area != null)
                          Text(
                            [
                              if (c.phone != null) formatPhone(c.phone!),
                              c.area,
                            ].whereType<String>().join(' · '),
                          ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 16),
                Text(
                  'No payment? Note what happened:',
                  style: Theme.of(context).textTheme.labelLarge,
                ),
                const SizedBox(height: 8),
                GridView.count(
                  crossAxisCount: 2,
                  shrinkWrap: true,
                  physics: const NeverScrollableScrollPhysics(),
                  mainAxisSpacing: 8,
                  crossAxisSpacing: 8,
                  childAspectRatio: 3,
                  children: [
                    _OutcomeButton(
                      icon: Icons.event,
                      label: 'Promise to pay',
                      onPressed: () => _visit(VisitOutcome.promise),
                    ),
                    _OutcomeButton(
                      icon: Icons.door_front_door,
                      label: 'Not home',
                      onPressed: () => _visit(VisitOutcome.notHome),
                    ),
                    _OutcomeButton(
                      icon: Icons.block,
                      label: 'Refused',
                      onPressed: () => _visit(VisitOutcome.refused),
                    ),
                    _OutcomeButton(
                      icon: Icons.moving,
                      label: 'Shifted',
                      onPressed: () => _visit(VisitOutcome.shifted),
                    ),
                  ],
                ),
                const Divider(height: 32),
                for (final l in _lines.reversed)
                  ListTile(
                    dense: true,
                    title: Text(_labels[l.kind] ?? l.kind),
                    subtitle: Text(l.occurredAt.substring(0, 10)),
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (l.delta != 0) Text(formatPaisa(l.delta)),
                        const SizedBox(width: 8),
                        Icon(
                          l.synced ? Icons.cloud_done : Icons.cloud_upload,
                          size: 18,
                        ),
                      ],
                    ),
                  ),
              ],
            ),
    );
  }
}

const _reasons = {
  'schedule': 'Credit schedule',
  'installment': 'Installment',
  'promise': 'Promised today',
};

/// Today's collection list for the agent's route.
class TodayScreen extends StatefulWidget {
  const TodayScreen({super.key, required this.recovery});
  final Recovery recovery;

  @override
  State<TodayScreen> createState() => _TodayScreenState();
}

class _TodayScreenState extends State<TodayScreen> {
  List<Map<String, Object?>>? _rows;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  void _load() {
    widget.recovery.today().then(
      (rows) => setState(() {
        _rows = rows;
        _error = null;
      }),
      onError: (Object e) => setState(() => _error = _friendly(e)),
    );
  }

  @override
  Widget build(BuildContext context) {
    final rows = _rows;
    final total =
        rows?.fold<int>(0, (s, r) => s + (r['amount_due'] as int)) ?? 0;
    return Scaffold(
      appBar: AppBar(
        title: const Text('Today'),
        actions: [DisplayButton(store: widget.recovery.store)],
      ),
      body: _error != null
          ? Padding(padding: const EdgeInsets.all(24), child: Text(_error!))
          : rows == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              children: [
                ListTile(
                  title: Text('${rows.length} to visit'),
                  trailing: Text(formatPaisa(total)),
                ),
                for (final r in rows)
                  Card(
                    margin: const EdgeInsets.symmetric(
                      horizontal: 12,
                      vertical: 5,
                    ),
                    child: ListTile(
                      leading: Initials(name: r['name'] as String),
                      title: Text(
                        r['name'] as String,
                        style: const TextStyle(fontWeight: FontWeight.w600),
                      ),
                      subtitle: Text(
                        [
                          _reasons[r['reason']] ?? '${r['reason']}',
                          if (r['area'] != null) r['area'] as String,
                          if ((r['days_late'] as int) > 0)
                            '${r['days_late']} days late',
                        ].join(' · '),
                      ),
                      trailing: AmountPill(
                        paisa: r['amount_due'] as int,
                        late: (r['days_late'] as int) > 0,
                      ),
                      onTap: () async {
                        await Navigator.of(context).push(
                          MaterialPageRoute<void>(
                            builder: (_) => CustomerScreen(
                              recovery: widget.recovery,
                              customerId: r['customer_id'] as String,
                            ),
                          ),
                        );
                        _load();
                      },
                    ),
                  ),
                if (rows.isEmpty)
                  const Padding(
                    padding: EdgeInsets.all(32),
                    child: Column(
                      children: [
                        Icon(Icons.check_circle_outline, size: 56),
                        SizedBox(height: 8),
                        Text(
                          'Nothing due today',
                          style: TextStyle(
                            fontSize: 18,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Text('Pull down to refresh.'),
                      ],
                    ),
                  ),
              ],
            ),
    );
  }
}

class PromisesScreen extends StatefulWidget {
  const PromisesScreen({super.key, required this.recovery});
  final Recovery recovery;

  @override
  State<PromisesScreen> createState() => _PromisesScreenState();
}

class _PromisesScreenState extends State<PromisesScreen> {
  List<Map<String, Object?>>? _rows;
  String? _error;

  @override
  void initState() {
    super.initState();
    widget.recovery.promises().then(
      (rows) => setState(() => _rows = rows),
      onError: (Object e) => setState(() => _error = _friendly(e)),
    );
  }

  @override
  Widget build(BuildContext context) {
    final rows = _rows;
    return Scaffold(
      appBar: AppBar(title: const Text('Promises')),
      body: _error != null
          ? Padding(padding: const EdgeInsets.all(24), child: Text(_error!))
          : rows == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              children: [
                for (final p in rows)
                  ListTile(
                    title: Text(p['customer_name'] as String),
                    subtitle: Text(
                      '${p['promise_date']} · ${p['promise_amount'] == null ? 'any amount' : formatPaisa(p['promise_amount'] as int)}',
                    ),
                    trailing: Text(
                      p['status'] as String,
                      style: TextStyle(
                        color: p['status'] == 'broken'
                            ? Theme.of(context).colorScheme.error
                            : null,
                      ),
                    ),
                  ),
                if (rows.isEmpty)
                  const Padding(
                    padding: EdgeInsets.all(24),
                    child: Text('No promises.'),
                  ),
              ],
            ),
    );
  }
}

class DashboardScreen extends StatelessWidget {
  const DashboardScreen({super.key, required this.recovery});
  final Recovery recovery;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Dashboard')),
      body: FutureBuilder<Map<String, Object?>>(
        future: recovery.dashboard(),
        builder: (context, snap) {
          if (snap.hasError) {
            return Padding(
              padding: const EdgeInsets.all(24),
              child: Text(_friendly(snap.error!)),
            );
          }
          final d = snap.data;
          if (d == null) {
            return const Center(child: CircularProgressIndicator());
          }
          final today = (d['today'] as Map).cast<String, Object?>();
          int v(Map<String, Object?> m, String k) => m[k] as int;
          Widget tile(String label, String value) => Card(
            child: ListTile(title: Text(label), trailing: Text(value)),
          );
          return ListView(
            padding: const EdgeInsets.all(12),
            children: [
              tile('Customers owe', formatPaisa(v(d, 'receivable'))),
              tile('Overdue installments', formatPaisa(v(d, 'overdue'))),
              tile('Sales today', formatPaisa(v(today, 'sales'))),
              tile(
                'Collected today',
                formatPaisa(
                  v(today, 'collected_at_shop') +
                      v(today, 'collected_by_agents'),
                ),
              ),
              tile('Cash in drawer', formatPaisa(v(d, 'cash_in_drawer'))),
              tile('Broken promises', '${d['broken_promises']}'),
              const Padding(
                padding: EdgeInsets.fromLTRB(8, 16, 8, 4),
                child: Text('Cash with agents'),
              ),
              for (final a in d['agents'] as List)
                tile(
                  (a as Map)['name'] as String,
                  formatPaisa(a['holding'] as int),
                ),
            ],
          );
        },
      ),
    );
  }
}

class _OutcomeButton extends StatelessWidget {
  const _OutcomeButton({
    required this.icon,
    required this.label,
    required this.onPressed,
  });
  final IconData icon;
  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => OutlinedButton.icon(
    onPressed: onPressed,
    icon: Icon(icon),
    label: Text(label),
  );
}

/// Amount and cash/bank for a collection, with quick amounts.
class CollectSheet extends StatefulWidget {
  const CollectSheet({super.key, required this.balance});
  final int balance;

  @override
  State<CollectSheet> createState() => _CollectSheetState();
}

class _CollectSheetState extends State<CollectSheet> {
  final _amount = TextEditingController();
  bool _bank = false;
  String? _error;

  int? get _typed {
    final p = parseRupees(_amount.text);
    return p != null && p > 0 ? p : null;
  }

  @override
  void initState() {
    super.initState();
    _amount.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _amount.dispose();
    super.dispose();
  }

  void _set(int paisa) => setState(() {
    _amount.text = rupeeText(paisa);
    _error = null;
  });

  void _save() {
    final paisa = parseRupees(_amount.text);
    if (paisa == null || paisa <= 0) {
      setState(() => _error = 'Enter an amount like 1500 or 1500.50');
      return;
    }
    Navigator.pop(context, (paisa, _bank));
  }

  @override
  Widget build(BuildContext context) {
    final quick = [50000, 100000, 200000];
    return Padding(
      padding: EdgeInsets.fromLTRB(
        16,
        0,
        16,
        16 + MediaQuery.of(context).viewInsets.bottom,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            'Collect payment',
            style: Theme.of(context).textTheme.titleLarge,
          ),
          const SizedBox(height: 12),
          TextField(
            controller: _amount,
            autofocus: true,
            style: const TextStyle(fontSize: 26),
            keyboardType: const TextInputType.numberWithOptions(decimal: true),
            decoration: InputDecoration(
              labelText: 'Amount (Rs)',
              errorText: _error,
            ),
            onSubmitted: (_) => _save(),
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 8,
            children: [
              if (widget.balance > 0)
                ActionChip(
                  label: Text('Full ${formatPaisa(widget.balance)}'),
                  onPressed: () => _set(widget.balance),
                ),
              for (final q in quick)
                ActionChip(
                  label: Text(formatPaisa(q)),
                  onPressed: () => _set(q),
                ),
            ],
          ),
          const SizedBox(height: 8),
          SegmentedButton<bool>(
            segments: const [
              ButtonSegment(value: false, label: Text('Cash')),
              ButtonSegment(value: true, label: Text('Bank / JazzCash')),
            ],
            selected: {_bank},
            onSelectionChanged: (v) => setState(() => _bank = v.first),
          ),
          if (_typed != null && _typed! > widget.balance)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: Text(
                widget.balance > 0
                    ? '⚠ More than they owe (${formatPaisa(widget.balance)}). '
                          'The extra becomes advance.'
                    : '⚠ They owe nothing now. This becomes advance.',
                style: TextStyle(color: Theme.of(context).colorScheme.tertiary),
              ),
            ),
          const SizedBox(height: 16),
          SizedBox(
            height: 56,
            child: FilledButton(
              onPressed: _save,
              child: Text(
                _typed == null
                    ? 'Save'
                    : 'Save ${formatPaisa(_typed!)} ${_bank ? 'bank' : 'cash'}',
                style: const TextStyle(fontSize: 18),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Initials in a coloured circle (same colour for the same name).
class Initials extends StatelessWidget {
  const Initials({super.key, required this.name});
  final String name;

  @override
  Widget build(BuildContext context) {
    final parts = name.split(RegExp(r'\s+')).where((w) => w.isNotEmpty);
    final text = parts.take(2).map((w) => w[0].toUpperCase()).join();
    final hue = name.codeUnits.fold<int>(0, (h, c) => (h * 31 + c) % 360);
    return CircleAvatar(
      backgroundColor: HSLColor.fromAHSL(
        1,
        hue.toDouble(),
        0.55,
        0.42,
      ).toColor(),
      foregroundColor: Colors.white,
      child: Text(text.isEmpty ? '?' : text),
    );
  }
}

/// Amount as a rounded pill; late ones in the warning colour.
class AmountPill extends StatelessWidget {
  const AmountPill({super.key, required this.paisa, this.late = false});
  final int paisa;
  final bool late;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = late ? scheme.error : scheme.primary;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        formatPaisa(paisa),
        style: TextStyle(color: color, fontWeight: FontWeight.w700),
      ),
    );
  }
}
