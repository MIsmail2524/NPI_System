// Typed wrappers over the Tauri commands in src-tauri/src/lib.rs.
import { invoke } from "@tauri-apps/api/core";

export type Session = { user_name: string; role: string; bill_prefix: string };
export type Status = { logged_in: boolean; pending: number; rejected: number; cursor: number };
export type SyncReport = { pushed: number; rejected: number; pulled: number; cursor: number };
export type Customer = {
  id: string;
  name: string;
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
  paid_now: number;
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
export type Rejected = { idempotency_key: string; kind: string; reason: string };

export const api = {
  login: (shopCode: string, phone: string, password: string) =>
    invoke<Session>("login", { shopCode, phone, password }),
  logout: () => invoke<void>("logout"),
  status: () => invoke<Status>("status"),
  syncNow: () => invoke<SyncReport>("sync_now"),
  searchCustomers: (query: string) => invoke<Customer[]>("search_customers", { query }),
  customer: (id: string) => invoke<Customer | null>("customer", { id }),
  statement: (id: string) => invoke<StatementLine[]>("statement", { id }),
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
};
