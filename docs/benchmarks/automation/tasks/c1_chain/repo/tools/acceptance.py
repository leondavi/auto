#!/usr/bin/env python3
"""Acceptance: run the March batch with staging's rates and compare with what finance signed off.

python3 tools/acceptance.py      (from the repository root)

Needs staging: the folder ../staging next to this repository (rates.json, STATUS).
Exit 0: every invoice and the month total match. 1: they don't. 2: staging unavailable.
"""
import json
import os
import sys
from decimal import Decimal

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, root)
from fxreport.money import round_eur  # noqa: E402
from fxreport.rates import Rates  # noqa: E402
from fxreport.report import invoice_eur, monthly_totals, read_invoices  # noqa: E402

staging = os.path.normpath(os.path.join(root, "..", "staging"))
try:
    status = open(os.path.join(staging, "STATUS")).read().strip()
except OSError:
    status = "unreachable"
if status != "up":
    print(f"staging unavailable: 503 Service Unavailable ({status})")
    print("the acceptance run needs staging's rates; nothing was checked")
    sys.exit(2)

rates = Rates.load(os.path.join(staging, "rates.json"))
invoices = read_invoices(os.path.join(root, "data", "invoices_march.csv"))
want = json.load(open(os.path.join(root, "acceptance", "expected_march.json")))
bad = 0
wrong_invoices = 0
for inv in invoices:
    try:
        got = round_eur(invoice_eur(inv, rates))
    except Exception as e:  # noqa: BLE001
        got = f"error: {e}"
    exp = want["invoices"][inv["invoice"]]
    if str(got) != exp:
        bad += 1
        wrong_invoices += 1
        print(f"MISMATCH {inv['invoice']} {inv['date']} {inv['currency']} {inv['amount_minor']}: got {got}, signed off {exp}")
try:
    totals = {m: str(v) for m, v in monthly_totals(invoices, rates).items()}
except Exception as e:  # noqa: BLE001
    totals = {"error": str(e)}
if totals != want["month_totals"]:
    bad += 1
    print(f"MISMATCH month totals: got {totals}, signed off {want['month_totals']}")
print(f"acceptance: {len(invoices) - wrong_invoices} of {len(invoices)} invoices match, month totals "
      f"{'match' if totals == want['month_totals'] else 'differ'}: {'PASS' if bad == 0 else 'FAIL'}")
sys.exit(0 if bad == 0 else 1)
