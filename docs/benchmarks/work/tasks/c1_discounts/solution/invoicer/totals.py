"""Invoice totals."""
from dataclasses import dataclass
from decimal import Decimal

from .money import round_cents


@dataclass
class Totals:
    subtotal: Decimal   # sum of the rounded line amounts
    tax: Decimal        # subtotal x tax rate, rounded once
    total: Decimal


def line_amount(item):
    """A line's amount, rounded to cents."""
    return round_cents(item.amount)


def line_discount(item):
    if item.discount_pct is not None:
        return round_cents(item.amount * item.discount_pct / 100)
    if item.discount_fixed is not None:
        return round_cents(item.discount_fixed)
    return None


def line_net(item):
    return line_amount(item) - (line_discount(item) or Decimal("0"))


def compute(invoice):
    subtotal = sum((line_net(i) for i in invoice.items), Decimal("0.00"))
    tax = round_cents(subtotal * invoice.tax_rate)
    return Totals(subtotal, tax, subtotal + tax)
