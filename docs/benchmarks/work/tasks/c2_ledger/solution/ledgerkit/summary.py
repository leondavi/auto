"""Monthly totals."""
from collections import OrderedDict
from decimal import Decimal


def monthly(transactions):
    """{'2026-01': {'in': Decimal, 'out': Decimal, 'count': int}, ...} in month order."""
    m = {}
    for t in transactions:
        k = f"{t.date.year:04d}-{t.date.month:02d}"
        b = m.setdefault(k, {"in": Decimal("0"), "out": Decimal("0"), "count": 0})
        if t.amount >= 0:
            b["in"] += t.amount
        else:
            b["out"] += -t.amount
        b["count"] += 1
    if m:
        keys = sorted(m)
        y, mo = map(int, keys[0].split("-"))
        last = keys[-1]
        while True:
            k = f"{y:04d}-{mo:02d}"
            m.setdefault(k, {"in": Decimal("0"), "out": Decimal("0"), "count": 0})
            if k == last:
                break
            y, mo = (y + 1, 1) if mo == 12 else (y, mo + 1)
    return OrderedDict(sorted(m.items()))
