# Research 05 — Making RetailOS easy to use

Date: 2026-12-20. Owner's request: as easy as Candela at the counter, not cluttered, every major task obvious. Candela itself was not installed (paid Windows software with its own licence); this note uses established usability principles and the counter workflow common to retail POS systems.

## Who uses it, and how
| User | Device | What they do most | Constraint |
|---|---|---|---|
| Cashier | Desktop at the counter | New sale, find customer, receive payment, print receipt | Customer waiting; mostly keyboard and barcode scanner |
| Manager / owner | Desktop | Stock in/out, purchases, day end, reports, recovery list | Interrupted often; needs the day's picture at a glance |
| Recovery agent | Low-end Android phone | Today's list, collect, promise, order | Outdoors, weak internet, one hand |

## Principles applied (Nielsen's heuristics plus the laws that matter most here)
1. **Visibility of system status**: always show online/offline and "waiting to sync" in one place; every save shows a short confirmation.
2. **Match the real world**: shop words, not software words: *New sale*, *Receive payment*, *Stock in / out*, *Day end*, *Udhaar*.
3. **User control and freedom**: Esc closes dialogs; nothing destructive without a confirmation; saved drafts are not lost by switching screens.
4. **Consistency**: every screen has the same header (title + one primary action); same place for messages; same keys everywhere.
5. **Error prevention**: validate as you type; disable Save until valid; confirm only irreversible actions.
6. **Recognition over recall**: the login remembers the shop and the last person on this computer; shortcuts are printed next to the menu items; search everywhere instead of codes to remember.
7. **Flexibility and efficiency**: function keys for the daily jobs (POS convention): F2 New sale, F3 Customers, F4 Products, F6 Stock in/out, F7 Recovery, F8 Day end, F9 Reports, F1 shows all keys.
8. **Minimalist design**: one menu grouped into a few areas instead of 15 tabs in a row; each person sees only what their role can use.
9. **Help users recover from errors**: messages say what happened and what to do, in plain language.
10. **Hick's law**: fewer top-level choices (6 groups) → faster decisions. **Fitts's law**: big targets for the frequent jobs (Home task buttons), at least 40 px high.

## Measures (checked on every screen change)
- New cash sale by barcode: scan → Enter → pay → print in ≤ 4 key presses after scanning.
- Any daily task reachable in one key press or one click from anywhere.
- Keyboard only: every screen usable without a mouse; visible focus.
- Text at least 15–16 px, contrast WCAG AA, works in light and dark.
