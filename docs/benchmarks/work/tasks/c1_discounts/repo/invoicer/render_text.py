"""Render an invoice as plain text."""
from .money import fmt
from .totals import compute, line_amount

WIDTH = 48


def render(invoice):
    t = compute(invoice)
    out = [f"Invoice {invoice.number}", f"Customer: {invoice.customer}", ""]
    for item in invoice.items:
        left = f"{item.description} x{item.quantity.normalize():f}"
        out.append(f"{left:<36}{fmt(line_amount(item)):>12}")
    out.append("-" * WIDTH)
    pct = (invoice.tax_rate * 100).normalize()
    out.append(f"{'Subtotal':<36}{fmt(t.subtotal):>12}")
    out.append(f"{f'Tax ({pct:f}%)':<36}{fmt(t.tax):>12}")
    out.append(f"{'Total ' + invoice.currency:<36}{fmt(t.total):>12}")
    return "\n".join(out) + "\n"
