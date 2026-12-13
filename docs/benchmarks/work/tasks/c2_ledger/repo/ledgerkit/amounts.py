"""Parse amounts as banks write them."""
from decimal import Decimal, InvalidOperation


def parse_amount(text):
    """'1234.50', '-12.00', '1.234,50' (European) -> Decimal."""
    s = text.strip().replace(" ", "")
    if "," in s:
        # European style: '.' groups thousands, ',' is the decimal mark
        s = s.replace(".", "").replace(",", ".")
    try:
        return Decimal(s)
    except InvalidOperation:
        raise ValueError(f"bad amount: {text!r}")
