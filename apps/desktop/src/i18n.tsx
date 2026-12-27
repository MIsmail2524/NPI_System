// Language for this computer: English, Urdu, or both together (English with
// the Urdu under it). Saved per computer like colours and text size.
//
// Text is written in English in the code and looked up in UR; anything not in
// the dictionary stays English, so a missing word never blanks the screen.

import { ReactNode, useSyncExternalStore } from "react";

export type Lang = "en" | "ur" | "both";

const KEY = "retailos.language.v1";
let current: Lang = load();
const listeners = new Set<() => void>();

function load(): Lang {
  try {
    const v = localStorage.getItem(KEY);
    return v === "ur" || v === "both" ? v : "en";
  } catch {
    return "en";
  }
}

export function getLang(): Lang {
  return current;
}

/** Changes the language and the page direction (Urdu alone reads right to left). */
export function setLang(lang: Lang) {
  current = lang;
  try {
    localStorage.setItem(KEY, lang);
  } catch {
    // Not saved; still used for this session.
  }
  applyLang();
  listeners.forEach((l) => l());
}

export function applyLang() {
  const root = document.documentElement;
  root.lang = current === "ur" ? "ur" : "en";
  root.dir = current === "ur" ? "rtl" : "ltr";
  root.dataset.lang = current;
}

/** Re-renders when the language changes. */
export function useLang(): Lang {
  return useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => current,
  );
}

/** Urdu for an English text, if we have it. */
export function urdu(text: string): string | undefined {
  return UR[text];
}

/** Plain text in the chosen language: for titles, placeholders, labels for
 *  screen readers and messages. "Both" joins them: "New sale · نئی فروخت". */
export function t(text: string, lang: Lang = current): string {
  if (lang === "en") return text;
  const u = UR[text];
  if (!u) return text;
  return lang === "ur" ? u : `${text} · ${u}`;
}

/** Visible text in the chosen language; "both" shows English with the Urdu
 *  under it, each in its own direction and font. */
export function L({ children }: { children: string }): ReactNode {
  const lang = useLang();
  const u = UR[children];
  if (lang === "en" || !u) return children;
  if (lang === "ur") return <span lang="ur">{u}</span>;
  return (
    <span className="bi">
      <span className="bi-en">{children}</span>
      <span className="bi-ur" lang="ur" dir="rtl">
        {u}
      </span>
    </span>
  );
}

/** A customer's or product's name as text: English, Urdu (when given) or both. */
export function nameText(en: string, ur: string | null | undefined, lang: Lang = current): string {
  const u = ur?.trim();
  if (!u || lang === "en") return en;
  return lang === "ur" ? u : `${en} · ${u}`;
}

/** A customer's or product's name on screen, following the language choice. */
export function Name({ en, ur }: { en: string; ur?: string | null }): ReactNode {
  const lang = useLang();
  const u = ur?.trim();
  if (!u || lang === "en") return en;
  if (lang === "ur")
    return (
      <span lang="ur" dir="rtl" title={en}>
        {u}
      </span>
    );
  return (
    <span className="bi">
      <span className="bi-en">{en}</span>
      <span className="bi-ur" lang="ur" dir="rtl">
        {u}
      </span>
    </span>
  );
}

export const LANG_CHOICES: [Lang, string][] = [
  ["en", "English"],
  ["ur", "اردو"],
  ["both", "English + اردو"],
];

/** Shop words in Urdu, as said at a Pakistani hardware counter. */
export const UR: Record<string, string> = {
  // Menu groups and screens
  Home: "ہوم",
  Sell: "فروخت",
  Customers: "گاہک",
  Stock: "اسٹاک",
  Money: "رقم",
  Reports: "رپورٹس",
  Marketing: "مارکیٹنگ",
  "Shop settings": "دکان کی ترتیبات",
  "New sale": "نئی فروخت",
  "Sales list": "بلوں کی فہرست",
  Orders: "آرڈرز",
  Quotations: "کوٹیشنز",
  "Special orders": "خصوصی آرڈرز",
  "Add recovery": "وصولی درج کریں",
  "Recovery list": "وصولی کی فہرست",
  Products: "اشیاء",
  "Stock in / out": "مال آیا / گیا",
  Purchases: "خریداری",
  "Cash & day end": "کیش اور دن کا اختتام",
  "Day report": "دن کی رپورٹ",
  Insights: "تجزیہ",
  "Reminders & offers": "یاددہانیاں اور آفرز",
  "Staff & devices": "عملہ اور آلات",
  WhatsApp: "واٹس ایپ",
  Settings: "ترتیبات",
  "Keyboard keys": "کی بورڈ کیز",
  // Screen hints
  "Today at a glance": "آج کا خلاصہ",
  "Cash, card or udhaar bill": "نقد، کارڈ یا ادھار بل",
  "All bills; add payments to unpaid ones": "تمام بل؛ باقی رقم وصول کریں",
  "Orders from agents, customers and the website": "ایجنٹ، گاہک اور ویب سائٹ کے آرڈرز",
  "Estimates for contractors and builders; bill them later": "ٹھیکیداروں کے لیے تخمینہ؛ بعد میں بل بنائیں",
  "Items not in stock, ordered from a supplier for a customer": "جو مال موجود نہیں، گاہک کے لیے سپلائر سے منگوائیں",
  "Enter money a customer paid": "گاہک کی دی ہوئی رقم درج کریں",
  "Find, statement, receive payment": "تلاش، کھاتہ، رقم وصولی",
  "Who to collect from today": "آج کس سے وصولی کرنی ہے",
  "Items, prices, stock": "اشیاء، قیمتیں، اسٹاک",
  "Goods received or sent out": "آیا ہوا یا بھیجا ہوا مال",
  "Supplier bills and payments": "سپلائر کے بل اور ادائیگیاں",
  "Expenses, returns, agent cash, day end, count notes": "اخراجات، واپسی، ایجنٹ کیش، دن کا اختتام، نوٹ گنتی",
  "Today's sales and cash": "آج کی فروخت اور کیش",
  "What sells, who buys, who owes": "کیا بکتا ہے، کون خریدتا ہے، کس کے ذمے ہے",
  "WhatsApp reminders, campaigns, follow-ups": "واٹس ایپ یاددہانیاں، مہمات، فالو اپ",
  "Accounts, passwords, lost devices": "اکاؤنٹس، پاس ورڈ، گم شدہ آلات",
  "Number, who gets messages, sent log": "نمبر، پیغام کسے جائے، بھیجے گئے پیغامات",
  "Printer, receipt, discount limit": "پرنٹر، رسید، رعایت کی حد",
  // Top bar and common actions
  "Find anything": "کچھ بھی تلاش کریں",
  "Sync now": "ابھی ہم آہنگ کریں",
  "Log out": "لاگ آؤٹ",
  Display: "ڈسپلے",
  Save: "محفوظ کریں",
  Cancel: "منسوخ",
  Close: "بند کریں",
  Print: "پرنٹ",
  Search: "تلاش",
  Add: "شامل کریں",
  Remove: "ہٹائیں",
  Yes: "ہاں",
  No: "نہیں",
  Total: "کل",
  Cash: "نقد",
  Bank: "بینک",
  Today: "آج",
  Name: "نام",
  Phone: "فون",
  Note: "نوٹ",
  Item: "چیز",
  Qty: "تعداد",
  Quantity: "تعداد",
  Unit: "اکائی",
  Price: "قیمت",
  Discount: "رعایت",
  Amount: "رقم",
  Balance: "بقایا",
  Owes: "ذمے",
  Advance: "پیشگی",
  // Sign-in
  "Sign in": "سائن ان",
  "Shop code": "دکان کا کوڈ",
  "Your phone number": "آپ کا فون نمبر",
  Password: "پاس ورڈ",
  "Not you?": "آپ نہیں؟",
  "Signing in as": "سائن ان بطور",
  "Signing in…": "سائن ان ہو رہا ہے…",
  // Home
  "Daily jobs": "روزانہ کے کام",
  "Needs attention": "توجہ طلب",
  Sales: "فروخت",
  "Udhaar given": "ادھار دیا",
  Collected: "وصول ہوا",
  Expenses: "اخراجات",
  "Customers owe": "گاہکوں کے ذمے",
  "Cash in drawer": "دراز میں کیش",
  "Good morning": "صبح بخیر",
  "Good afternoon": "سہ پہر بخیر",
  "Good evening": "شام بخیر",
  // New sale
  "Scan barcode or type item name / code": "بارکوڈ اسکین کریں یا چیز کا نام / کوڈ لکھیں",
  "+ Item not in list": "+ فہرست سے باہر کی چیز",
  "No items yet.": "ابھی کوئی چیز نہیں۔",
  "Customer (for udhaar)": "گاہک (ادھار کے لیے)",
  "Cash received": "وصول شدہ نقد",
  "Card / bank / JazzCash": "کارڈ / بینک / جاز کیش",
  "Save bill": "بل محفوظ کریں",
  "Save & print": "محفوظ اور پرنٹ",
  "Hold bill": "بل روکیں",
  "Clear bill": "بل صاف کریں",
  "On hold": "روکے گئے",
  "Start a new bill": "نیا بل شروع کریں",
  "On udhaar:": "ادھار:",
  "Saving…": "محفوظ ہو رہا ہے…",
  "Give back": "واپس دیں",
  "Discount on whole bill (optional)": "پورے بل پر رعایت (اختیاری)",
  Items: "اشیاء",
  // Customers
  "Receive payment": "رقم وصول کریں",
  "New customer": "نیا گاہک",
  Statement: "کھاتہ",
  "Remind on WhatsApp": "واٹس ایپ پر یاد دلائیں",
  "Copy message": "پیغام کاپی کریں",
  "Choose a customer": "گاہک منتخب کریں",
  "Name in Urdu": "اردو میں نام",
  "Add Urdu name": "اردو نام شامل کریں",
  // Quotations and special orders
  "New quotation": "نئی کوٹیشن",
  "Save quotation": "کوٹیشن محفوظ کریں",
  "Bill it": "بل بنائیں",
  "Customer agreed": "گاہک راضی ہے",
  Declined: "انکار",
  "Send on WhatsApp": "واٹس ایپ پر بھیجیں",
  "Copy as new": "نئی کاپی بنائیں",
  "+ New special order": "+ نیا خصوصی آرڈر",
  "Asked for": "مانگا گیا",
  Ordered: "منگوایا",
  Arrived: "پہنچ گیا",
  "Ordered from supplier": "سپلائر سے منگوا لیا",
  "It has arrived": "پہنچ گیا ہے",
  "Customer collected it": "گاہک لے گیا",
  // Settings
  "Display (this computer)": "ڈسپلے (یہ کمپیوٹر)",
  Language: "زبان",
  Colours: "رنگ",
  "Text size": "لکھائی کا سائز",
  Light: "روشن",
  Dark: "گہرا",
  Automatic: "خودکار",
  Normal: "عام",
  Large: "بڑا",
  "Extra large": "بہت بڑا",
  "Save settings": "ترتیبات محفوظ کریں",
};
