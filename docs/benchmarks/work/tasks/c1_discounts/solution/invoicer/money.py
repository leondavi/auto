"""Money helpers. All amounts are Decimals; rounding is half-up to the currency's unit."""
from decimal import Decimal, ROUND_HALF_UP, InvalidOperation

CENT = Decimal("0.01")
UNIT = Decimal("1")
NO_CENTS = {"JPY", "KRW"}


def to_decimal(value, what="amount"):
    if isinstance(value, bool):
        raise ValueError(f"{what}: not a number: {value!r}")
    try:
        d = Decimal(str(value))
    except (InvalidOperation, ValueError):
        raise ValueError(f"{what}: not a number: {value!r}")
    if not d.is_finite():
        raise ValueError(f"{what}: not a number: {value!r}")
    return d


def round_cents(d, currency=None):
    return d.quantize(UNIT if currency in NO_CENTS else CENT, rounding=ROUND_HALF_UP)


def fmt(d, currency=None):
    r = round_cents(d, currency)
    return f"{r:.0f}" if currency in NO_CENTS else f"{r:.2f}"
