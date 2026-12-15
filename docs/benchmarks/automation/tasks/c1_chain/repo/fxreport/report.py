"""Monthly EUR totals."""
import csv
from collections import OrderedDict
from datetime import date
from decimal import Decimal

from .money import from_minor, round_eur


def read_invoices(path):
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    return [{"invoice": r["invoice"], "date": date.fromisoformat(r["date"]),
             "currency": r["currency"], "amount_minor": int(r["amount_minor"])} for r in rows]


def invoice_eur(inv, rates):
    amount = from_minor(inv["amount_minor"], inv["currency"])
    return amount / rates.rate_on(inv["currency"], inv["date"])


def monthly_totals(invoices, rates):
    """{"2026-03": Decimal(...)}: each month's EUR total, rounded once per month."""
    sums = {}
    for inv in invoices:
        month = inv["date"].strftime("%Y-%m")
        sums[month] = sums.get(month, Decimal(0)) + invoice_eur(inv, rates)
    return OrderedDict((m, round_eur(v)) for m, v in sorted(sums.items()))
