"""Render an invoice as plain text."""
from .money import fmt
from .totals import compute, line_amount, line_discount

WIDTH = 48


def render(invoice):
    c = invoice.currency
    t = compute(invoice)
    out = [f"Invoice {invoice.number}", f"Customer: {invoice.customer}", ""]
    for item in invoice.items:
        left = f"{item.description} x{item.quantity.normalize():f}"
        out.append(f"{left:<36}{fmt(line_amount(item, c), c):>12}")
        d = line_discount(item, c)
        if d is not None:
            label = f"  discount {item.discount_pct.normalize():f}%" if item.discount_pct is not None else "  discount"
            out.append(f"{label:<36}{'-' + fmt(d, c):>12}")
    out.append("-" * WIDTH)
    ds = [line_discount(i, c) for i in invoice.items if line_discount(i, c) is not None]
    if ds:
        out.append(f"{'Discounts':<36}{'-' + fmt(sum(ds), c):>12}")
    pct = (invoice.tax_rate * 100).normalize()
    out.append(f"{'Subtotal':<36}{fmt(t.subtotal, c):>12}")
    if invoice.code:
        out.append(f"{'Code ' + invoice.code:<36}{'-' + fmt(t.code_discount, c):>12}")
    out.append(f"{f'Tax ({pct:f}%)':<36}{fmt(t.tax, c):>12}")
    out.append(f"{'Total ' + c:<36}{fmt(t.total, c):>12}")
    return "\n".join(out) + "\n"
