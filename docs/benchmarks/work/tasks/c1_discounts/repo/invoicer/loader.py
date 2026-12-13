"""Load an invoice from a JSON file or dict."""
import json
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
        items.append(LineItem(str(raw["description"]), qty, price))
    rate = to_decimal(data["tax_rate"], "tax_rate")
    if not (Decimal(0) <= rate <= Decimal(1)):
        raise ValueError("tax_rate must be between 0 and 1")
    return Invoice(str(data["number"]), str(data["customer"]), str(data["currency"]), rate, items)


def load(path):
    with open(path) as f:
        return load_dict(json.load(f))
