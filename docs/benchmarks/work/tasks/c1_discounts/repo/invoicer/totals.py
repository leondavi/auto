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


def compute(invoice):
    subtotal = sum((line_amount(i) for i in invoice.items), Decimal("0.00"))
    tax = round_cents(subtotal * invoice.tax_rate)
    return Totals(subtotal, tax, subtotal + tax)
