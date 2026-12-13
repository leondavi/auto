"""Parse amounts as banks write them."""
import re
from decimal import Decimal, InvalidOperation


def parse_amount(text):
    """'1234.50', '-1,234.50', '1.234,50' (European) -> Decimal. The last separator is the decimal mark."""
    s = text.strip().replace(" ", "")
    neg = s.startswith("(") and s.endswith(")")
    if neg:
        s = s[1:-1]
    last = max(s.rfind(","), s.rfind("."))
    if last >= 0 and len(s) - last - 1 != 3:
        mark = s[last]
        group = "." if mark == "," else ","
        s = s.replace(group, "").replace(mark, ".")
    elif last >= 0:
        # only thousands groups, e.g. 1,234 or 1.234.567
        s = re.sub(r"[.,]", "", s)
    try:
        return -Decimal(s) if neg else Decimal(s)
    except InvalidOperation:
        raise ValueError(f"bad amount: {text!r}")
