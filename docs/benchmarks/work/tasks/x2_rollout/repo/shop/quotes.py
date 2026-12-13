"""shop.quotes: quotes helpers."""
from shop.pricing import fetch_price

def normalise_quote_0(records, limit=None):
    """Normalise quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_basket_1(records, limit=None):
    """Split basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_order_2(records, limit=None):
    """Build order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_line_3(records, limit=None):
    """Merge line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_order_4(records, limit=None):
    """Format order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_plan_5(records, limit=None):
    """Apply plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_line_6(records, limit=None):
    """Rank line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_order_7(records, limit=None):
    """Build order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_basket_8(records, limit=None):
    """Merge basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def historic_batch_9(line, when):
    """The batch line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def total_quote_10(skus, currency):
    """Sum the unit prices of several quote SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def load_bundle_11(records, limit=None):
    """Load bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_invoice_12(records, limit=None):
    """Format invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_voucher_13(records, limit=None):
    """Load voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_plan_14(records, limit=None):
    """Score plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_listing_15(records, limit=None):
    """Format listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_voucher_16(records, limit=None):
    """Apply voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_quote_17(records, limit=None):
    """Load quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_invoice_18(records, limit=None):
    """Merge invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_quote_19(records, limit=None):
    """Merge quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_invoice_20(records, limit=None):
    """Collect invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_batch_21(records, limit=None):
    """Split batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def historic_basket_22(line, when):
    """The basket line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def score_bundle_23(records, limit=None):
    """Score bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def price_listing_24(item):
    """Price one listing line in EUR."""
    unit = fetch_price(item["sku"], "EUR")
    return unit * item.get("qty", 1)

def collect_voucher_25(records, limit=None):
    """Collect voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_plan_26(records, limit=None):
    """Load plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_order_27(records, limit=None):
    """Normalise order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_voucher_28(records, limit=None):
    """Score voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_refund_29(records, limit=None):
    """Format refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_batch_30(records, limit=None):
    """Merge batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_quote_31(records, limit=None):
    """Load quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_invoice_32(records, limit=None):
    """Merge invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_voucher_33(records, limit=None):
    """Score voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_batch_34(records, limit=None):
    """Apply batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_order_35(records, limit=None):
    """Normalise order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_invoice_36(records, limit=None):
    """Collect invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_basket_37(records, limit=None):
    """Format basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_bundle_38(records, limit=None):
    """Flag bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_invoice_39(records, limit=None):
    """Build invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_basket_40(records, limit=None):
    """Merge basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_plan_41(records, limit=None):
    """Build plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_line_42(records, limit=None):
    """Check line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_voucher_43(records, limit=None):
    """Check voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_quote_44(records, limit=None):
    """Load quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_plan_45(records, limit=None):
    """Format plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_quote_46(records, limit=None):
    """Load quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_quote_47(records, limit=None):
    """Split quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_voucher_48(records, limit=None):
    """Split voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_voucher_49(records, limit=None):
    """Build voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_offer_50(records, limit=None):
    """Split offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_quote_51(records, limit=None):
    """Check quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_listing_52(records, limit=None):
    """Merge listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_quote_53(records, limit=None):
    """Score quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_bundle_54(records, limit=None):
    """Split bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out
