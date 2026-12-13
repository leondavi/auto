"""Render an invoice's lines as CSV."""
import csv
import io

from .money import fmt
from .totals import line_amount, line_discount, line_net

HEADER = ["description", "quantity", "unit_price", "amount", "discount", "net"]


def render(invoice):
    c = invoice.currency
    buf = io.StringIO()
    wr = csv.writer(buf, lineterminator="\n")
    wr.writerow(HEADER)
    for item in invoice.items:
        d = line_discount(item, c)
        wr.writerow([item.description, f"{item.quantity.normalize():f}", fmt(item.unit_price, c), fmt(line_amount(item, c), c),
                     "" if d is None else fmt(d, c), fmt(line_net(item, c), c)])
    return buf.getvalue()
