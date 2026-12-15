"""Amounts: from the invoice file's minor units to Decimal, and rounding."""
from decimal import Decimal, ROUND_HALF_EVEN

# ISO 4217 decimals (docs/INVOICES.md).
CURRENCY_DECIMALS = {"EUR": 2, "USD": 2, "GBP": 2, "CHF": 2, "JPY": 0, "KRW": 0}


def from_minor(amount_minor, currency):
    """An invoice amount in minor units -> Decimal in units of `currency`."""
    if currency not in CURRENCY_DECIMALS:
        raise ValueError(f"unknown currency {currency}")
    return Decimal(int(amount_minor)).scaleb(-CURRENCY_DECIMALS[currency])


def round_eur(value):
    """Round to cents, half to even."""
    return Decimal(value).quantize(Decimal("0.01"), rounding=ROUND_HALF_EVEN)
