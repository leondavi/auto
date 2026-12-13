"""Load an invoice from a JSON file or dict."""
import datetime
import json
import os
import re
from decimal import Decimal

from .models import Invoice, LineItem
from .money import to_decimal

REQUIRED = ("number", "customer", "currency", "tax_rate", "items")


def load_dict(data):
    for key in REQUIRED:
        if key not in data:
            raise ValueError(f"invoice: missing {key!r}")
    items = []
    for i, raw in enumerate(data["items"], 1):
        for key in ("description", "quantity", "unit_price"):
            if key not in raw:
                raise ValueError(f"item {i}: missing {key!r}")
        qty = to_decimal(raw["quantity"], f"item {i} quantity")
        price = to_decimal(raw["unit_price"], f"item {i} unit_price")
        if qty <= 0:
            raise ValueError(f"item {i}: quantity must be positive")
        if price < 0:
            raise ValueError(f"item {i}: unit_price must not be negative")
        item = LineItem(str(raw["description"]), qty, price)
        if "discount" in raw:
            item.discount_pct, item.discount_fixed = parse_discount(raw["discount"], i, item)
        items.append(item)
    rate = to_decimal(data["tax_rate"], "tax_rate")
    if not (Decimal(0) <= rate <= Decimal(1)):
        raise ValueError("tax_rate must be between 0 and 1")
    inv = Invoice(str(data["number"]), str(data["customer"]), str(data["currency"]), rate, items)
    if data.get("code"):
        code = str(data["code"]).upper()
        codes = {k.upper(): v for k, v in json.load(open(CODES_FILE)).items()}
        if code not in codes:
            raise ValueError(f"unknown code {data['code']!r}")
        if "date" not in data:
            raise ValueError("invoice: a code needs a 'date'")
        when = datetime.date.fromisoformat(data["date"])
        if when > datetime.date.fromisoformat(codes[code]["expires"]):
            raise ValueError(f"code {code} expired")
        inv.code, inv.code_percent = code, Decimal(str(codes[code]["percent"]))
    return inv


CODES_FILE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "codes.json")


def load(path):
    with open(path) as f:
        return load_dict(json.load(f))


PCT = re.compile(r"\d+(\.\d{1,2})?%")
FIXED = re.compile(r"\d+(\.\d{1,2})?")


def parse_discount(raw, i, item):
    if isinstance(raw, (int, float)) and not isinstance(raw, bool):
        raw = str(raw)
    if not isinstance(raw, str):
        raise ValueError(f"item {i}: bad discount {raw!r}")
    if PCT.fullmatch(raw):
        pct = Decimal(raw[:-1])
        if pct > 100:
            raise ValueError(f"item {i}: discount over 100%")
        return pct, None
    if FIXED.fullmatch(raw):
        amt = Decimal(raw)
        if amt > item.amount:
            raise ValueError(f"item {i}: discount larger than the line amount")
        return None, amt
    raise ValueError(f"item {i}: bad discount {raw!r}")
