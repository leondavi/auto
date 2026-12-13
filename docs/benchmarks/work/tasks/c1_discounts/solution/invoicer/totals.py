"""Invoice totals."""
from dataclasses import dataclass
from decimal import Decimal

from .money import round_cents


@dataclass
class Totals:
    subtotal: Decimal   # sum of the line nets
    tax: Decimal
    total: Decimal
    code_discount: Decimal = Decimal("0")


def line_amount(item, currency=None):
    return round_cents(item.amount, currency)


def line_discount(item, currency=None):
    if item.discount_pct is not None:
        return round_cents(item.amount * item.discount_pct / 100, currency)
    if item.discount_fixed is not None:
        return round_cents(item.discount_fixed, currency)
    return None


def line_net(item, currency=None):
    return line_amount(item, currency) - (line_discount(item, currency) or Decimal("0"))


def compute(invoice):
    c = invoice.currency
    subtotal = sum((line_net(i, c) for i in invoice.items), Decimal("0"))
    code = round_cents(subtotal * invoice.code_percent / 100, c) if invoice.code_percent is not None else Decimal("0")
    tax = round_cents((subtotal - code) * invoice.tax_rate, c)
    return Totals(subtotal, tax, subtotal - code + tax, code)
