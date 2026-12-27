// Menu structure: a few groups in shop words, each screen with the roles that
// may use it and, for daily jobs, a function key.

export type Role = "owner" | "manager" | "cashier" | "agent";

export type Screen =
  | "home"
  | "sale"
  | "sales"
  | "addRecovery"
  | "orders"
  | "quotes"
  | "special"
  | "customers"
  | "recovery"
  | "products"
  | "stock"
  | "purchases"
  | "money"
  | "reports"
  | "insights"
  | "marketing"
  | "staff"
  | "whatsapp"
  | "settings";

export type Icon = "home" | "cart" | "users" | "box" | "wallet" | "chart" | "megaphone" | "gear";

export type NavItem = { id: Screen; label: string; hint: string; key?: string; roles: Role[] };
export type NavGroup = { label: string; icon: Icon; items: NavItem[] };

const ALL: Role[] = ["owner", "manager", "cashier", "agent"];
const COUNTER: Role[] = ["owner", "manager", "cashier"];
const MANAGERS: Role[] = ["owner", "manager"];

export const HOME: NavItem = { id: "home", label: "Home", hint: "Today at a glance", key: "Alt+H", roles: ALL };

export const GROUPS: NavGroup[] = [
  {
    label: "Sell",
    icon: "cart",
    items: [
      { id: "sale", label: "New sale", hint: "Cash, card or udhaar bill", key: "F2", roles: COUNTER },
      { id: "sales", label: "Sales list", hint: "All bills; add payments to unpaid ones", key: "F9", roles: COUNTER },
      { id: "orders", label: "Orders", hint: "Orders from agents, customers and the website", roles: COUNTER },
      { id: "quotes", label: "Quotations", hint: "Estimates for contractors and builders; bill them later", roles: COUNTER },
      { id: "special", label: "Special orders", hint: "Items not in stock, ordered from a supplier for a customer", roles: COUNTER },
    ],
  },
  {
    label: "Customers",
    icon: "users",
    items: [
      { id: "addRecovery", label: "Add recovery", hint: "Enter money a customer paid", key: "F7", roles: COUNTER },
      { id: "customers", label: "Customers", hint: "Find, statement, receive payment", key: "F3", roles: ALL },
      { id: "recovery", label: "Recovery list", hint: "Who to collect from today", roles: ALL },
    ],
  },
  {
    label: "Stock",
    icon: "box",
    items: [
      { id: "products", label: "Products", hint: "Items, prices, stock", key: "F4", roles: ALL },
      { id: "stock", label: "Stock in / out", hint: "Goods received or sent out", key: "F6", roles: COUNTER },
      { id: "purchases", label: "Purchases", hint: "Supplier bills and payments", roles: MANAGERS },
    ],
  },
  {
    label: "Money",
    icon: "wallet",
    items: [{ id: "money", label: "Cash & day end", hint: "Expenses, returns, agent cash, day end, count notes", key: "F8", roles: COUNTER }],
  },
  {
    label: "Reports",
    icon: "chart",
    items: [
      { id: "reports", label: "Day report", hint: "Today's sales and cash", roles: COUNTER },
      { id: "insights", label: "Insights", hint: "What sells, who buys, who owes", roles: MANAGERS },
    ],
  },
  {
    label: "Marketing",
    icon: "megaphone",
    items: [{ id: "marketing", label: "Reminders & offers", hint: "WhatsApp reminders, campaigns, follow-ups", roles: MANAGERS }],
  },
  {
    label: "Shop settings",
    icon: "gear",
    items: [
      { id: "staff", label: "Staff & devices", hint: "Accounts, passwords, lost devices", roles: MANAGERS },
      { id: "whatsapp", label: "WhatsApp", hint: "Number, who gets messages, sent log", roles: ["owner"] },
      { id: "settings", label: "Settings", hint: "Printer, receipt, discount limit", roles: ALL },
    ],
  },
];

/** Groups and items this role may use; empty groups are dropped. */
export function menuFor(role: string): NavGroup[] {
  return GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => i.roles.includes(role as Role)) })).filter(
    (g) => g.items.length > 0,
  );
}

export function allItems(role: string): NavItem[] {
  return [HOME, ...menuFor(role).flatMap((g) => g.items)];
}

/** Screen for a key press, if this role has one. */
export function screenForKey(role: string, e: { key: string; altKey: boolean }): Screen | null {
  if (e.altKey && e.key.toLowerCase() === "h") return "home";
  const item = allItems(role).find((i) => i.key === e.key);
  return item?.id ?? null;
}
