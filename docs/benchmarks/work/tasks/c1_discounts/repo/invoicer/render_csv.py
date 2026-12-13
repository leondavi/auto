"""Render an invoice's lines as CSV."""
import csv
import io

from .money import fmt
from .totals import line_amount

HEADER = ["description", "quantity", "unit_price", "amount"]


def render(invoice):
    buf = io.StringIO()
    wr = csv.writer(buf, lineterminator="\n")
    wr.writerow(HEADER)
    for item in invoice.items:
        wr.writerow([item.description, f"{item.quantity.normalize():f}", fmt(item.unit_price), fmt(line_amount(item))])
    return buf.getvalue()
