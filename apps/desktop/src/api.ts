// Typed wrappers over the Tauri commands in src-tauri/src/lib.rs.
import { invoke as tauriInvoke } from "@tauri-apps/api/core";

/** True inside the desktop app; false in a plain browser (`pnpm dev` preview). */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  // Fake data only in development or a preview build (VITE_PREVIEW=1), never in a release.
  if (!inTauri && (import.meta.env.DEV || import.meta.env.VITE_PREVIEW === "1")) {
    const { previewInvoke } = await import("./preview");
    return (await previewInvoke(cmd, args)) as T;
  }
  return tauriInvoke<T>(cmd, args);
}

export type Session = { user_name: string; role: string; bill_prefix: string };
export type Status = { logged_in: boolean; pending: number; rejected: number; cursor: number };
export type SyncReport = { pushed: number; rejected: number; pulled: number; cursor: number };
export type Customer = {
  id: string;
  name: string;
  /** Name in Urdu, if given. */
  name_ur?: string | null;
  phone: string | null;
  area: string | null;
  balance: number;
};
export type StatementLine = {
  id: string;
  kind: string;
  occurred_at: string;
  delta: number;
  running_balance: number;
  synced: boolean;
};
export type CustomerInput = {
  id?: string | null;
  name: string;
  phone?: string | null;
  cnic?: string | null;
  address?: string | null;
  area?: string | null;
  assigned_agent_id?: string | null;
  code?: string | null;
  phone2?: string | null;
  city?: string | null;
  allow_credit?: boolean | null;
  recovery_frequency?: Frequency | null;
  recovery_amount?: number | null;
  recovery_anchor?: string | null;
  marketing_opt_in?: boolean | null;
  /** Name in Urdu; empty clears it. */
  name_ur?: string | null;
};
export type BillLine = {
  product_id: string | null;
  description: string;
  quantity: number;
  unit: string;
  unit_factor: number;
  unit_price: number;
};
export type BillInput = {
  customer_id: string | null;
  lines: BillLine[];
  discount: number;
  /** Cash received now (paisa). */
  paid_now: number;
  /** Card / bank / wallet received now (paisa). */
  paid_bank: number;
  walk_in_name: string | null;
  walk_in_phone: string | null;
};
export type PaymentMethod = "cash" | "bank";
export type PackUnit = { name: string; factor: number; price: number | null };
export type Product = {
  id: string;
  name: string;
  /** Name in Urdu, if given. */
  name_ur?: string | null;
  code: string | null;
  category: string | null;
  base_unit: string;
  retail_price: number;
  wholesale_price: number | null;
  cost_price: number | null;
  pack_units: PackUnit[];
  active: boolean;
  stock: number;
};
export type ProductInput = Omit<Product, "stock"> & { barcodes: string[]; reorder_level?: number | null };
export type Supplier = { id: string; name: string; phone: string | null; code: string | null };
export type PurchaseInput = {
  purchase_id: string;
  supplier_id: string;
  invoice_no: string | null;
  lines: { product_id: string; quantity: number; unit_factor: number; unit_cost: number }[];
  paid_cash: number;
  paid_bank: number;
};
export type Frequency = "daily" | "weekly" | "fortnightly" | "monthly";
export type InstallmentInput = {
  customer_id: string;
  cash_price: number;
  markup: { kind: "percent"; value: number } | { kind: "fixed"; value: number };
  advance: number;
  installments: number;
  frequency: Frequency;
  first_due: string;
};
export type Due = { seq: number; date: string; amount: number };
export type PlanAmounts = {
  cash_price: number;
  markup: number;
  installment_price: number;
  advance: number;
  financed: number;
};
export type DayTotals = {
  sales: number;
  discounts: number;
  credit_given: number;
  collected_at_shop: number;
  collected_by_agents: number;
  agent_handovers: number;
  expenses: number;
  returns: number;
  cash_movement: number;
};
export type DayReport = {
  date: string;
  totals: DayTotals;
  closings: { id: string; expected_cash: number; counted_cash: number; variance: number; created_at: string }[];
  cash_balance: number;
};
export type Dashboard = {
  today: DayTotals;
  receivable: number;
  customers_owing: number;
  overdue: number;
  plans_overdue: number;
  cash_in_drawer: number;
  agents: { agent_id: string; name: string; holding: number }[];
  broken_promises: number;
};
export type Promise_ = {
  visit_id: string;
  customer_id: string;
  customer_name: string;
  promise_date: string;
  promise_amount: number | null;
  paid_since: number;
  status: "kept" | "broken" | "upcoming";
};
export type Settings = {
  shop_name: string;
  cashier_discount_bps: number;
  receipt_header: string;
  receipt_footer: string;
  receipt_width: number;
  payment_reminders: boolean;
  reminder_hour: number;
  stock_locations: string[];
  order_reminder_hours: number;
};
export type Rejected = { idempotency_key: string; kind: string; reason: string };

export const api = {
  login: (shopCode: string, phone: string, password: string) =>
    invoke<Session>("login", { shopCode, phone, password }),
  logout: () => invoke<void>("logout"),
  status: () => invoke<Status>("status"),
  syncNow: () => invoke<SyncReport>("sync_now"),
  searchCustomers: (query: string) => invoke<Customer[]>("search_customers", { query }),
  customer: (id: string) => invoke<Customer | null>("customer", { id }),
  setCustomerUrduName: (id: string, nameUr: string) => invoke<void>("set_customer_urdu_name", { id, nameUr }),
  statement: (id: string) => invoke<StatementLine[]>("statement", { id }),
  sales: (query: string, unpaidOnly: boolean) => invoke<SaleRow[]>("sales", { query, unpaidOnly }),
  saveCustomer: (input: CustomerInput) => invoke<string>("save_customer", { input }),
  recordPayment: (customerId: string, amount: number) =>
    invoke<string>("record_payment", { customerId, amount }),
  createBill: (input: BillInput) => invoke<{ id: string; number: string }>("create_bill", { input }),
  createInstallmentSale: (input: InstallmentInput) =>
    invoke<string>("create_installment_sale", { input }),
  previewSchedule: (financed: number, installments: number, frequency: Frequency, firstDue: string) =>
    invoke<Due[]>("preview_schedule", { financed, installments, frequency, firstDue }),
  planAmounts: (cashPrice: number, markupBps: number, advance: number) =>
    invoke<PlanAmounts>("plan_amounts", { cashPrice, markupBps, advance }),
  rejected: () => invoke<Rejected[]>("rejected"),
  recordReturn: (customerId: string | null, amount: number, refundCash: boolean, reason: string) =>
    invoke<string>("record_return", { customerId, amount, refundCash, reason }),
  recordWriteOff: (customerId: string, amount: number, reason: string) =>
    invoke<string>("record_write_off", { customerId, amount, reason }),
  recordExpense: (category: string, amount: number, note: string | null) =>
    invoke<string>("record_expense", { category, amount, note }),
  recordHandover: (agentId: string, counted: number) =>
    invoke<string>("record_handover", { agentId, counted }),
  recordDayClose: (businessDate: string, countedCash: number, note: string | null) =>
    invoke<string>("record_day_close", { businessDate, countedCash, note }),
  dayReport: (date?: string) =>
    invoke<DayReport>("fetch_report", { path: date ? `/v1/reports/day?date=${date}` : "/v1/reports/day" }),
  dashboard: () => invoke<Dashboard>("fetch_report", { path: "/v1/reports/dashboard" }),
  promises: () => invoke<Promise_[]>("fetch_report", { path: "/v1/reports/promises" }),
  settings: () => invoke<Settings>("fetch_report", { path: "/v1/settings" }),
  saveSettings: (settings: Omit<Settings, "shop_name">) => invoke<Settings>("save_settings", { settings }),
  getPrinter: () => invoke<string | null>("get_printer"),
  setPrinter: (printer: string) => invoke<void>("set_printer", { printer }),
  receiptPreview: (billId: string) => invoke<string[]>("receipt_preview", { billId }),
  printReceipt: (billId: string) => invoke<void>("print_receipt", { billId }),
  recordPaymentBy: (customerId: string, amount: number, method: PaymentMethod) =>
    invoke<string>("record_payment_by", { customerId, amount, method }),
  searchProducts: (query: string) => invoke<Product[]>("search_products", { query }),
  findProducts: (query: string, category: string | null) =>
    invoke<Product[]>("find_products", { query, category }),
  productCategories: () => invoke<string[]>("product_categories"),
  productByCode: (code: string) => invoke<Product | null>("product_by_code", { code }),
  saveProduct: (product: ProductInput) => invoke<string>("save_product", { product }),
  moveStock: (stockMove: StockMoveInput) => invoke<string>("move_stock", { stockMove }),
  adjustStock: (productId: string, quantity: number, reason: string, note: string | null) =>
    invoke<string>("adjust_stock", { productId, quantity, reason, note }),
  suppliers: () => invoke<Supplier[]>("suppliers"),
  saveSupplier: (supplier: { id: string; name: string; phone: string | null; address: string | null; code: string | null }) =>
    invoke<string>("save_supplier", { supplier }),
  recordPurchase: (purchase: PurchaseInput) => invoke<string>("record_purchase", { purchase }),
  recordSupplierPayment: (supplierId: string, amount: number, method: PaymentMethod) =>
    invoke<string>("record_supplier_payment", { supplierId, amount, method }),
  online: <T,>(method: "GET" | "POST" | "PUT", path: string, body?: unknown) =>
    invoke<T>("online", { method, path, body: body ?? null }),
};

export type StaffMember = { id: string; name: string; phone: string | null; role: string; active: boolean };
export type Device = {
  id: string;
  name: string;
  bill_prefix: string;
  last_user: string | null;
  last_seen_at: string | null;
  revoked: boolean;
};
export type OrderStatus = "open" | "confirmed" | "dispatched" | "delivered" | "fulfilled" | "cancelled";
export type Order = {
  id: string;
  number: number;
  customer_id: string;
  customer_name: string;
  customer_phone: string | null;
  channel: string;
  status: OrderStatus;
  note: string | null;
  delivery_address: string | null;
  status_note: string | null;
  created_at: string;
  lines: { description: string; quantity: number; unit: string }[];
};
export type IntegrationKey = {
  id: string;
  name: string;
  hint: string;
  created_at: string;
  last_used_at: string | null;
  revoked_at: string | null;
};
export type Recipient = { event: string; phone: string; label: string };
export type MessageLog = {
  id: string;
  event: string;
  recipient: string;
  template: string;
  status: string;
  attempts: number;
  last_error: string | null;
  created_at: string;
};

export type StockMoveInput = {
  move_id: string;
  direction: "in" | "out";
  lines: { product_id: string; quantity: number; unit_factor: number }[];
  party: string | null;
  reference: string | null;
  note: string | null;
  location: string | null;
};
export type StockLine = {
  id: number;
  product_id: string;
  product_name: string;
  quantity: number;
  kind: string;
  party: string | null;
  reference: string | null;
  reason: string | null;
  location: string | null;
  source_id: string;
  occurred_at: string;
  user_name: string | null;
  balance_after: number;
};
export type DueItem = {
  customer_id: string;
  name: string;
  phone: string | null;
  area: string | null;
  agent_id: string | null;
  balance: number;
  reason: "schedule" | "installment" | "promise";
  amount_due: number;
  due_date: string;
  days_late: number;
};
export type RecoverySummary = {
  from: string;
  to: string;
  collected: number;
  by_person: { user_id: string; name: string; role: string; collected: number; payments: number; visits: number; promises: number }[];
  by_day: { date: string; collected: number }[];
};
export type RecoveryPlan = {
  frequency: Frequency | null;
  amount: number | null;
  anchor: string | null;
  marketing_opt_in: boolean;
  price_tier?: "retail" | "wholesale";
};
export type ProductSales = { product_id: string; name: string; category: string | null; quantity: number; amount: number; stock: number };
export type CustomerFigure = { customer_id: string; name: string; phone: string | null; area: string | null; value: number; balance: number };
export type Insights = {
  days: number;
  top_products: ProductSales[];
  not_selling: ProductSales[];
  low_stock: { product_id: string; name: string; stock: number; reorder_level: number }[];
  stock_value: number;
  top_customers: CustomerFigure[];
  top_debtors: CustomerFigure[];
  inactive_customers: CustomerFigure[];
  new_customers: number;
  sales_by_day: { date: string; bills: number; amount: number }[];
};
export type Audience =
  | { kind: "all" }
  | { kind: "area"; area: string }
  | { kind: "inactive"; days: number }
  | { kind: "category"; category: string };
export type Campaign = {
  id: string;
  name: string;
  template: string;
  audience: Audience;
  queued: number;
  sent: number;
  failed: number;
  created_at: string;
};
export type Task = {
  id: string;
  title: string;
  due_date: string;
  customer_id: string | null;
  customer_name: string | null;
  assigned_to: string | null;
  assigned_name: string | null;
  done: boolean;
};
export type SaleRow = {
  id: string;
  number: string;
  occurred_at: string;
  customer_id: string | null;
  customer_name: string | null;
  walk_in_name: string | null;
  total: number;
  discount: number;
  paid_at_sale: number;
  on_account: number;
  remaining: number;
  synced: boolean;
};
