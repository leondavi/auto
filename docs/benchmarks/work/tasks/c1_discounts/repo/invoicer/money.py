"""Money helpers. All amounts are Decimals; rounding is half-up to cents."""
from decimal import Decimal, ROUND_HALF_UP, InvalidOperation

CENT = Decimal("0.01")


def to_decimal(value, what="amount"):
    """Parse a JSON number or string into a Decimal, or raise ValueError."""
    if isinstance(value, bool):
        raise ValueError(f"{what}: not a number: {value!r}")
    try:
        d = Decimal(str(value))
    except (InvalidOperation, ValueError):
        raise ValueError(f"{what}: not a number: {value!r}")
    if not d.is_finite():
        raise ValueError(f"{what}: not a number: {value!r}")
    return d


def round_cents(d):
    """Round half-up to cents: 2.345 -> 2.35."""
    return d.quantize(CENT, rounding=ROUND_HALF_UP)


def fmt(d):
    """Format with two decimals and no thousands separator: 1234.5 -> '1234.50'."""
    return f"{round_cents(d):.2f}"
