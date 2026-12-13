"""Read one bank's CSV export into transactions."""
import csv
import json
import os
from dataclasses import dataclass
from datetime import date
from decimal import Decimal
from typing import Optional

from .amounts import parse_amount
from .dates import parse_date

BANKS = json.load(open(os.path.join(os.path.dirname(__file__), "banks.json")))


@dataclass(frozen=True)
class Transaction:
    date: date
    description: str
    amount: Decimal
    account: str            # the bank id
    ref: Optional[str]      # the bank's transaction reference, when the export has one
    source: str             # the file it came from


def read_statement(path, bank):
    cfg = BANKS[bank]
    cols = cfg["columns"]
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    if not rows:
        return []
    order = cfg["date_order"]
    out = []
    for n, r in enumerate(rows, 2):
        d = parse_date(r[cols["date"]], order)
        if d is None:
            raise ValueError(f"{os.path.basename(path)} line {n}: bad date {r[cols['date']]!r}")
        ref = r.get(cols["ref"]) if "ref" in cols else None
        out.append(Transaction(d, r[cols["description"]].strip(), parse_amount(r[cols["amount"]]), bank,
                               (ref or "").strip() or None, os.path.basename(path)))
    return out
