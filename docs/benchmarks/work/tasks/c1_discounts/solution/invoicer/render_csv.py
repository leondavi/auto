"""Render an invoice's lines as CSV."""
import csv
import io

from .money import fmt
from .totals import line_amount, line_discount, line_net

HEADER = ["description", "quantity", "unit_price", "amount", "discount", "net"]


def render(invoice):
    buf = io.StringIO()
    wr = csv.writer(buf, lineterminator="\n")
    wr.writerow(HEADER)
    for item in invoice.items:
        wr.writerow([item.description, f"{item.quantity.normalize():f}", fmt(item.unit_price), fmt(line_amount(item)), "" if line_discount(item) is None else fmt(line_discount(item)), fmt(line_net(item))])
    return buf.getvalue()
