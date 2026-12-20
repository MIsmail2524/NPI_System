# Research 06 — Usability tests (three test users)

Date: 2026-12-20. Method: task walk-throughs in the desktop app's browser preview (made-up data), acting as three test users, plus automated phone-app checks. Each problem found was fixed and the task repeated. This does not replace testing with real staff at the shop (see "Next" below).

## Test users
| User | Age / habits | Set-up used | Main tasks |
|---|---|---|---|
| **Young cashier** | 20s, fast, keyboard and barcode scanner | Normal text, light colours, 1280×720 laptop | Two-item cash sale, recovery entry, mistake in a discount |
| **Middle-aged manager** | 40s, mouse, reads every label | Normal text, light colours, 1366×768 | Pay a supplier, close the day with a cash difference |
| **Older owner** | 60s+, mouse, weaker eyesight | Extra large text, dark colours, 1366×768 | Correct stock of an item, sale with discount, undo a removed item |
| **Agent (phone)** | any age, one hand, outdoors | Phone at double text size, dark colours (automated test) | Collect a payment, sign in |

## Results
| Task | User | Result before fix | Problem found | Fix |
|---|---|---|---|---|
| Cash sale with scanner, F10 | Young | Done | Success message covered the scan box label | Messages moved to the bottom-left of the work area |
| Cash sale | Young (1280 px) | Amount column cut off | Table too wide for small laptops | Payment panel narrower below 1440 px; boxes sized to text |
| Discount mistake (150 %) | Young | Blocked, but confusing | Two identical error messages; a % box accepted "150150" | Same message replaces itself; % box takes at most 3 digits; line error shown in red under the item |
| Save when offline | Young | Blocked | Message said "not saved" and "saved" at once | "Bill not saved. It is still on the screen: press F10 to try again." Bill kept after reload |
| Pay supplier without choosing one | Manager | Blocked | Message appeared at the bottom, far from the Supplier box | Error shown under the Supplier box, cursor moved there |
| Pay supplier by bank | Manager | Done | Old pop-up said "Cancel = cash" (easy to get wrong) | Proper dialog with Cash / Bank buttons |
| Selected option | Manager | Hard to see | Chosen button shown by a pale colour only | Tick ✓ and a border on the chosen option (not colour alone) |
| Close the day, Rs 500 short | Manager | Done | "difference -Rs 500" unclear; no confirmation | Confirmation: "counted Rs 31,500 against Rs 32,000 expected — Rs 500 short", Cancel focused by default |
| Change stock (damaged) | Older owner | Done | Old pop-ups: "Damaged or lost? (Cancel = count correction)" | Dialog: reason list in plain words, quantity − / +, "Stock after: 9 pc" preview |
| Sale at Extra large text | Older owner | Price cut off, table scrolled sideways | Fixed widths | Widths grow with text; payment panel moves under the items at large text |
| Display menu | Older owner | Done | "Aa" alone not clear; menu stayed open over the screen | Labelled "Aa Display"; closes on outside click, Esc or screen change |
| Remove an item by mistake | Older owner | Done | — | Undo in the message brought the line back with its discount |
| Collect payment (phone) | Agent | Done | No warning when more than owed; Save did not say what | Warning about advance; button reads "Save Rs 6,000.00 cash" |
| Sign in / collect at double text, dark | Agent | Passes | — | Automated tests fail on any overflow |

## Rules now applied everywhere
- **Prevent**: money boxes accept only digits and one point; quantities only whole numbers with − / + buttons; % boxes at most 100; phone and CNIC checked as you type; Save explains what is missing instead of silently failing.
- **Show**: every error next to its box, in red with ⚠ and words (not colour alone); chosen options have a tick; Rs or % written inside each discount box.
- **Recover**: Undo after removing an item; unfinished bill kept through power cuts, crashes and screen changes; confirmation before anything that cannot be changed (clear bill, close day, block device, disable staff); a crash screen with "Try again" that loses nothing.
- **See**: Light, Dark or Automatic colours; Normal, Large or Extra large text, on desktop and phone.

## Next
- Watch two real cashiers and one agent use it for a day; note where they hesitate.
- Urdu labels, then repeat these tests in Urdu.
