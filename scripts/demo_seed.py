#!/usr/bin/env python3
"""Fill the local demo shop with made-up data through the real API.

Run by `scripts/run.sh demo` after the demo shop exists. All names, phones
and amounts are invented. Never run against a production server.
"""
import json
import sys
import urllib.error
import urllib.request
import uuid
from datetime import date, datetime, timezone

API = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8080"
SHOP = "demo"
PASSWORD = "demo-password-123"
OWNER, CASHIER, AGENT = "03000000001", "03000000002", "03000000003"


def call(method, path, token=None, body=None):
    req = urllib.request.Request(API + path, method=method)
    req.add_header("content-type", "application/json")
    if token:
        req.add_header("authorization", f"Bearer {token}")
    data = json.dumps(body).encode() if body is not None else None
    try:
        with urllib.request.urlopen(req, data, timeout=30) as r:
            text = r.read().decode()
            return r.status, json.loads(text) if text else None
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        return e.code, json.loads(text) if text.startswith("{") else text


def login(phone):
    status, body = call("POST", "/v1/auth/login", body={
        "shop_code": SHOP, "phone": phone, "password": PASSWORD,
        "device_id": str(uuid.uuid5(uuid.NAMESPACE_URL, f"retailos-demo-seed-{phone}")),
        "device_name": "demo seed",
    })
    if status != 200:
        sys.exit(f"login {phone} failed: {status} {body}")
    return body


def now():
    return datetime.now(timezone.utc).isoformat()


def push(token, items):
    status, body = call("POST", "/v1/sync/push", token, {"mutations": [
        {"idempotency_key": str(uuid.uuid4()), "occurred_at": now(),
         "mutation": {"type": t, "data": d}} for t, d in items]})
    if status != 200:
        sys.exit(f"push failed: {status} {body}")
    bad = [r for r in body["results"] if r["status"] == "rejected"]
    if bad:
        sys.exit(f"rejected: {bad}")


owner = login(OWNER)
token = owner["access_token"]
status, existing = call("GET", "/v1/staff", token)
if status == 200 and len(existing) > 1:
    print("Demo data already present; nothing to do.")
    sys.exit(0)

for name, phone, role in [("Ali (cashier)", CASHIER, "cashier"), ("Bilal (agent)", AGENT, "agent")]:
    status, body = call("POST", "/v1/staff", token,
                        {"name": name, "phone": phone, "role": role, "password": PASSWORD})
    if status not in (201, 409):
        sys.exit(f"staff {name}: {status} {body}")
_, staff = call("GET", "/v1/staff", token)
agent_id = next(s["id"] for s in staff if s["role"] == "agent")

products = [
    ("Door hinge 4 inch", "1001", 15000, 9000, "Hardware", ("dz", 12)),
    ("Wood screws 1 inch (box)", "1002", 25000, 16000, "Hardware", None),
    ("PVC pipe 1/2 inch", "1003", 45000, 30000, "Plumbing", None),
    ("Water tap (chrome)", "1004", 120000, 80000, "Plumbing", None),
    ("LED bulb 12W", "1005", 35000, 22000, "Electric", ("box", 10)),
    ("Wall paint 1 litre", "1006", 95000, 70000, "Paint", None),
]
ids = {}
items = []
for name, code, price, cost, cat, pack in products:
    pid = str(uuid.uuid4())
    ids[code] = pid
    items.append(("product_upsert", {
        "id": pid, "name": name, "code": code, "barcodes": [f"8960000{code}"],
        "category": cat, "base_unit": "pc", "retail_price": price, "wholesale_price": None,
        "cost_price": cost, "active": True, "reorder_level": 5,
        "pack_units": [{"name": pack[0], "factor": pack[1], "price": None}] if pack else [],
    }))
items.append(("stock_move", {
    "move_id": str(uuid.uuid4()), "direction": "in", "party": "Karachi Hardware Traders",
    "reference": "GP-1001", "note": "Opening stock (demo)",
    "lines": [{"product_id": ids[c], "quantity": q} for c, q in
              [("1001", 120), ("1002", 40), ("1003", 60), ("1004", 15), ("1005", 50), ("1006", 4)]],
}))
customers = [
    ("Hamza Traders", "03011111111", "Saddar", True),
    ("Usman Khan", "03022222222", "Saddar", True),
    ("Farah Ahmed", "03033333333", "Gulshan", False),
    ("Zubair Electric", "03044444444", "Gulshan", True),
    ("Nadia Bibi", None, "Korangi", False),
]
cids = []
for name, phone, area, opt_in in customers:
    cid = str(uuid.uuid4())
    cids.append(cid)
    items.append(("customer_upsert", {
        "id": cid, "name": name, "phone": phone, "area": area, "assigned_agent_id": agent_id,
        "marketing_opt_in": opt_in,
        "recovery_frequency": "weekly" if name == "Hamza Traders" else None,
        "recovery_amount": 200000 if name == "Hamza Traders" else None,
        "recovery_anchor": date.today().isoformat() if name == "Hamza Traders" else None,
    }))
push(token, items)

prefix = owner["device"]["bill_prefix"]
line = lambda code, desc, qty, price: {
    "product_id": ids[code], "description": desc, "quantity": qty, "unit": "pc",
    "unit_factor": 1, "unit_price": price}
push(token, [
    ("bill", {"bill_id": str(uuid.uuid4()), "number": f"{prefix}-000001", "customer_id": cids[0],
              "discount": 0, "paid_now": 0,
              "lines": [line("1004", "Water tap (chrome)", 5, 120000), line("1003", "PVC pipe 1/2 inch", 10, 45000)]}),
    ("bill", {"bill_id": str(uuid.uuid4()), "number": f"{prefix}-000002", "customer_id": None,
              "discount": 0, "paid_now": 70000, "walk_in_name": "Walk-in buyer",
              "lines": [line("1005", "LED bulb 12W", 2, 35000)]}),
])
agent = login(AGENT)
push(agent["access_token"], [
    ("payment", {"payment_id": str(uuid.uuid4()), "customer_id": cids[0], "amount": 150000}),
])
print("Demo shop ready: 6 products, 5 customers, 2 bills, 1 agent payment.")
