// Browser preview with made-up data, used only by `pnpm dev` outside the
// desktop shell so screens can be reviewed without the Tauri build. Never
// part of a release build (see `invoke` in api.ts).

const today = new Date().toISOString().slice(0, 10);
const id = () => crypto.randomUUID();

const totals = {
  sales: 4_250_000,
  discounts: 25_000,
  credit_given: 900_000,
  collected_at_shop: 350_000,
  collected_by_agents: 150_000,
  agent_handovers: 0,
  expenses: 120_000,
  returns: 0,
  cash_movement: 3_200_000,
};

const customers = [
  { id: "c1", name: "Hamza Traders", name_ur: "حمزہ ٹریڈرز", phone: "03011111111", area: "Saddar", balance: 900_000 },
  { id: "c2", name: "Usman Khan", name_ur: "عثمان خان", phone: "03022222222", area: "Saddar", balance: 0 },
  { id: "c3", name: "Farah Ahmed", phone: "03033333333", area: "Gulshan", balance: 125_000 },
  { id: "c4", name: "Zubair Electric", phone: "03044444444", area: "Gulshan", balance: -20_000 },
];

const products = [
  ["p1", "Door hinge 4 inch", "1001", "Hardware", 15_000, 108, { name: "dz", factor: 12, price: null }],
  ["p2", "Wood screws 1 inch (box)", "1002", "Hardware", 25_000, 40, null],
  ["p3", "PVC pipe 1/2 inch", "1003", "Plumbing", 45_000, 50, null],
  ["p4", "Water tap (chrome)", "1004", "Plumbing", 120_000, 10, null],
  ["p5", "LED bulb 12W", "1005", "Electric", 35_000, 48, { name: "box", factor: 10, price: null }],
  ["p6", "Wall paint 1 litre", "1006", "Paint", 95_000, 4, null],
].map(([pid, name, code, category, price, stock, pack]) => ({
  id: pid,
  name,
  name_ur: ({ p1: "دروازے کا قبضہ 4 انچ", p3: "پی وی سی پائپ آدھا انچ", p4: "پانی کی ٹونٹی (کروم)" } as Record<string, string>)[pid as string] ?? null,
  code,
  category,
  base_unit: "pc",
  retail_price: price,
  wholesale_price: null,
  cost_price: Math.round((price as number) * 0.65),
  pack_units: pack ? [pack] : [],
  active: true,
  stock,
}));

const online: Record<string, unknown> = {
  "/v1/staff": [
    { id: "u1", name: "Demo Owner", phone: "03000000001", role: "owner", active: true },
    { id: "u2", name: "Ali (cashier)", phone: "03000000002", role: "cashier", active: true },
    { id: "u3", name: "Bilal (agent)", phone: "03000000003", role: "agent", active: true },
  ],
  "/v1/recovery/today": [
    { customer_id: "c1", name: "Hamza Traders", phone: "03011111111", area: "Saddar", agent_id: "u3", balance: 900_000, reason: "schedule", amount_due: 200_000, due_date: today, days_late: 0 },
    { customer_id: "c3", name: "Farah Ahmed", phone: "03033333333", area: "Gulshan", agent_id: "u3", balance: 125_000, reason: "installment", amount_due: 50_000, due_date: today, days_late: 3 },
  ],
  "/v1/recovery/summary": {
    from: today, to: today, collected: 150_000,
    by_person: [{ user_id: "u3", name: "Bilal (agent)", role: "agent", collected: 150_000, payments: 1, visits: 3, promises: 1 }],
    by_day: [{ date: today, collected: 150_000 }],
  },
  "/v1/integrations": [
    { id: "k1", name: "Shop website", hint: "x9Qa", created_at: `${today}T08:00:00Z`, last_used_at: `${today}T11:58:00Z`, revoked_at: null },
  ],
  "/v1/campaigns": [
    { id: "cp1", name: "Eid greeting", template: "festival_greeting", audience: { kind: "all" }, queued: 120, sent: 112, failed: 3, created_at: `${today}T07:00:00Z` },
  ],
  "/v1/tasks": [],
  "/v1/quotations": [
    {
      id: "q1", number: 4, customer_id: null, party_name: "Rashid Builders", party_phone: "03001234567", valid_until: today, note: "Site: Satellite Town, deliver by loader",
      total: 1_740_000, status: "open", bill_number: null, created_by_name: "Demo Owner", created_at: `${today}T09:00:00Z`,
      lines: [
        { product_id: "p1", description: "Door hinge 4 inch", quantity: 24, unit: "pc", unit_price: 15_000, discount: 0, amount: 360_000 },
        { product_id: null, description: "Cement bag", quantity: 10, unit: "bag", unit_price: 140_000, discount: 20_000, amount: 1_380_000 },
      ],
    },
  ],
  "/v1/special-orders": [
    { id: "so1", number: 2, customer_id: "c1", party_name: "Hamza Traders", party_phone: "03011111111", item: "Grohe kitchen mixer, chrome", quantity: 2, unit: "pc", quoted_price: 1_850_000, supplier_id: "s1", supplier_name: "Karachi Hardware Traders", expected_on: today, note: "Advance Rs 5,000 taken", status: "ordered", created_at: `${today}T08:00:00Z`, updated_at: `${today}T08:30:00Z` },
    { id: "so2", number: 3, customer_id: null, party_name: "Usman Khan", party_phone: "03019998887", item: "Brass door handle set (antique)", quantity: 4, unit: "set", quoted_price: null, supplier_id: null, supplier_name: null, expected_on: null, note: null, status: "requested", created_at: `${today}T10:00:00Z`, updated_at: `${today}T10:00:00Z` },
  ],
  "/v1/notifications": [
    { id: "n1", event: "order", recipient: "+923215556667", template: "order_received", status: "sent", attempts: 1, last_error: null, created_at: `${today}T11:41:00Z` },
    { id: "n2", event: "payment", recipient: "+923011111111", template: "payment_received", status: "sent", attempts: 1, last_error: null, created_at: `${today}T10:12:00Z` },
    { id: "n3", event: "reminder", recipient: "+923033333333", template: "payment_reminder", status: "failed", attempts: 3, last_error: "Number is not on WhatsApp", created_at: `${today}T09:00:00Z` },
    { id: "n4", event: "order", recipient: "+923011111111", template: "order_dispatched", status: "queued", attempts: 0, last_error: null, created_at: `${today}T11:55:00Z` },
  ],
  "/v1/notification-recipients": [],
};

const orders = [
  {
    id: "o3", number: 3, customer_id: "c5", customer_name: "Web Buyer", customer_phone: "03215556667", channel: "website", status: "open",
    note: "Website order NPI-0003: Call before coming", delivery_address: "Street 4, Satellite Town, Sargodha", status_note: null,
    created_at: `${today}T11:40:00Z`,
    lines: [{ description: "Door hinge 4 inch", quantity: 24, unit: "pc" }, { description: "Wood screws 1 inch (box)", quantity: 2, unit: "pc" }],
  },
  {
    id: "o2", number: 2, customer_id: "c1", customer_name: "Hamza Traders", customer_phone: "03011111111", channel: "agent", status: "confirmed",
    note: null, delivery_address: null, status_note: null, created_at: `${today}T09:10:00Z`,
    lines: [{ description: "PVC pipe 1/2 inch", quantity: 40, unit: "pc" }],
  },
  {
    id: "o1", number: 1, customer_id: "c3", customer_name: "Farah Ahmed", customer_phone: "03033333333", channel: "customer", status: "dispatched",
    note: null, delivery_address: null, status_note: "Loader rickshaw, driver Aslam 0300 1234567", created_at: `${today}T08:05:00Z`,
    lines: [{ description: "Wall paint 1 litre", quantity: 4, unit: "pc" }],
  },
];

const reports: Record<string, unknown> = {
  "/v1/reports/dashboard": {
    today: totals, receivable: 1_025_000, customers_owing: 2, overdue: 50_000, plans_overdue: 1,
    cash_in_drawer: 3_200_000, agents: [{ agent_id: "u3", name: "Bilal (agent)", holding: 150_000 }], broken_promises: 0,
  },
  "/v1/reports/day": { date: today, totals, lines: [], closings: [], cash_balance: 3_200_000 },
  "/v1/reports/promises": [],
  "/v1/settings": {
    shop_name: "Demo Hardware Store", cashier_discount_bps: 200, receipt_header: "", receipt_footer: "Thank you!",
    receipt_width: 48, payment_reminders: false, reminder_hour: 10,
    stock_locations: ["Sargodha Dukan", "Godam 1", "Godam 2"],
    order_reminder_hours: 2,
  },
};

export async function previewInvoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  await new Promise((r) => setTimeout(r, 60));
  const role = new URLSearchParams(location.search).get("role") ?? "owner";
  // ?fail=1 makes every save fail like a lost connection, to test recovery.
  if (new URLSearchParams(location.search).get("fail") === "1" && /^(create_|record_|save_|move_|adjust_|sync_now)/.test(cmd)) {
    throw new Error("error sending request for url (http://127.0.0.1:8080/v1/sync/push): connection refused");
  }
  switch (cmd) {
    case "login":
      return { user_name: role === "cashier" ? "Ali" : role === "agent" ? "Bilal" : "Demo Owner", role, bill_prefix: "D01" };
    case "status":
      return { logged_in: true, pending: 0, rejected: 0, cursor: 42 };
    case "sync_now":
      return { pushed: 0, rejected: 0, pulled: 0, cursor: 42 };
    case "rejected":
      return [];
    case "search_customers": {
      const q = String(args.query ?? "").toLowerCase();
      return customers.filter((c) => c.name.toLowerCase().includes(q) || (c.name_ur ?? "").includes(q));
    }
    case "customer":
      return customers.find((c) => c.id === args.id) ?? null;
    case "set_customer_urdu_name": {
      const c = customers.find((x) => x.id === args.id) as { name_ur?: string | null } | undefined;
      if (c) c.name_ur = String(args.nameUr ?? "").trim() || null;
      return null;
    }
    case "statement":
      return [
        { id: id(), kind: "bill", occurred_at: `${today}T09:30:00Z`, delta: 1_050_000, running_balance: 1_050_000, synced: true },
        { id: id(), kind: "payment", occurred_at: `${today}T15:10:00Z`, delta: -150_000, running_balance: 900_000, synced: true },
      ];
    case "search_products": {
      const q = String(args.query ?? "").toLowerCase();
      return products.filter((p) => `${p.name} ${p.name_ur ?? ""} ${p.code} ${p.category}`.toLowerCase().includes(q));
    }
    case "find_products": {
      const q = String(args.query ?? "").toLowerCase();
      const c = args.category as string | null;
      return products.filter((p) => (!c || p.category === c) && `${p.name} ${p.name_ur ?? ""} ${p.code} ${p.category}`.toLowerCase().includes(q));
    }
    case "product_categories":
      return [...new Set(products.map((p) => p.category as string))].sort();
    case "product_by_code":
      return products.find((p) => p.code === args.code || `8960000${p.code}` === args.code) ?? null;
    case "suppliers":
      return [{ id: "s1", name: "Karachi Hardware Traders", phone: "02134567890", code: null }];
    case "fetch_report":
      return reports[String(args.path).split("?")[0]] ?? null;
    case "online": {
      const path = String(args.path).split("?")[0];
      if (path === "/v1/orders") {
        const status = new URLSearchParams(String(args.path).split("?")[1] ?? "").get("status") ?? "open";
        return orders.filter((o) => (status === "active" ? ["open", "confirmed", "dispatched"].includes(o.status) : o.status === status));
      }
      if (path === "/v1/reports/insights") return insights();
      if (path === "/v1/campaigns" && args.method === "POST") return { id: "x", audience: 87, queued: 0 };
      if (path === "/v1/stock/movements")
        return [
          { id: "m1", product_id: "p1", product_name: "Door hinge 4 inch", kind: "purchase", quantity: 200, balance_after: 340, location: "Godam 1", party: "Karachi Hardware Traders", reason: null, reference: "GP-118", user_name: "Owner", occurred_at: `${today}T08:30:00Z` },
          { id: "m2", product_id: "p1", product_name: "Door hinge 4 inch", kind: "sale", quantity: -24, balance_after: 316, location: "Shop", party: null, reason: "Bill D01-000003", reference: null, user_name: "Counter", occurred_at: `${today}T11:20:00Z` },
          { id: "m3", product_id: "p2", product_name: "Cement bag", kind: "stock_out", quantity: -10, balance_after: 90, location: "Godam 1", party: "Site: Satellite Town", reason: null, reference: "GP-119", user_name: "Owner", occurred_at: `${today}T10:00:00Z` },
        ];
      if (path === "/v1/history/sales" || path.endsWith("/history")) return [];
      return online[path] ?? {};
    }
    case "sales": {
      const all = [
        { id: "b3", number: "D01-000003", occurred_at: `${today}T11:20:00Z`, customer_id: "c3", customer_name: "Farah Ahmed", walk_in_name: null, total: 125_000, discount: 0, paid_at_sale: 0, on_account: 125_000, remaining: 125_000, synced: false },
        { id: "b2", number: "D01-000002", occurred_at: `${today}T10:05:00Z`, customer_id: null, customer_name: null, walk_in_name: "Walk-in buyer", total: 70_000, discount: 0, paid_at_sale: 70_000, on_account: 0, remaining: 0, synced: true },
        { id: "b1", number: "D01-000001", occurred_at: `${today}T09:30:00Z`, customer_id: "c1", customer_name: "Hamza Traders", walk_in_name: null, total: 1_050_000, discount: 10_000, paid_at_sale: 0, on_account: 1_050_000, remaining: 900_000, synced: true },
      ];
      const q = String(args.query ?? "").toLowerCase();
      return all.filter(
        (b) =>
          (!args.unpaidOnly || b.remaining > 0) &&
          `${b.number} ${b.customer_name ?? ""} ${b.walk_in_name ?? ""}`.toLowerCase().includes(q),
      );
    }
    case "get_printer":
      return null;
    case "create_bill":
      return { id: id(), number: "D01-000003" };
    case "receipt_preview":
      return ["Demo Hardware Store", "Bill D01-000003", "Total Rs 1,200.00"];
    default:
      return id(); // every other command records something and returns its id
  }
}

function insights() {
  return {
    days: 30,
    top_products: products.slice(0, 4).map((p, i) => ({ product_id: p.id, name: p.name, category: p.category, quantity: 40 - i * 8, amount: (40 - i * 8) * (p.retail_price as number), stock: p.stock })),
    not_selling: [products[5]].map((p) => ({ product_id: p.id, name: p.name, category: p.category, quantity: 0, amount: 0, stock: p.stock })),
    low_stock: [{ product_id: "p6", name: "Wall paint 1 litre", stock: 4, reorder_level: 5 }],
    stock_value: 18_450_000,
    top_customers: customers.slice(0, 2).map((c) => ({ customer_id: c.id, name: c.name, phone: c.phone, area: c.area, value: 1_050_000, balance: c.balance })),
    top_debtors: customers.filter((c) => c.balance > 0).map((c) => ({ customer_id: c.id, name: c.name, phone: c.phone, area: c.area, value: c.balance, balance: c.balance })),
    inactive_customers: [],
    new_customers: 4,
    sales_by_day: Array.from({ length: 14 }, (_, i) => ({ date: `d${i}`, bills: 10 + (i % 5), amount: 2_000_000 + ((i * 7919) % 9) * 300_000 })),
  };
}
