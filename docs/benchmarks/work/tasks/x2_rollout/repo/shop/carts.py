"""shop.carts: carts helpers."""
from shop.pricing import fetch_price

def normalise_order_0(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_bundle_1(records, limit=None):
    """Format bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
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

def merge_batch_2(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_batch_3(records, limit=None):
    """Normalise batch records; keep at most `limit`."""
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

def check_line_4(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_quote_5(records, limit=None):
    """Apply quote records; keep at most `limit`."""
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

def collect_order_6(records, limit=None):
    """Collect order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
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

def price_order_7(item):
    """Price one order line in USD."""
    unit = fetch_price(item["sku"], "USD")
    return unit * item.get("qty", 1)

def check_line_8(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def historic_quote_9(line, when):
    """The quote line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def rank_quote_10(records, limit=None):
    """Rank quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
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

def load_offer_11(records, limit=None):
    """Load offer records; keep at most `limit`."""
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

def load_order_12(records, limit=None):
    """Load order records; keep at most `limit`."""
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

def check_batch_13(records, limit=None):
    """Check batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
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

def apply_bundle_14(records, limit=None):
    """Apply bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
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

def build_plan_15(records, limit=None):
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

def collect_basket_16(records, limit=None):
    """Collect basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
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

def check_voucher_17(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_voucher_18(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_listing_19(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_listing_20(records, limit=None):
    """Check listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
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

def build_basket_21(records, limit=None):
    """Build basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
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

def flag_quote_22(records, limit=None):
    """Flag quote records; keep at most `limit`."""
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

def collect_invoice_23(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_batch_24(records, limit=None):
    """Build batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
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

def merge_line_25(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_quote_26(records, limit=None):
    """Flag quote records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("quote_id") or r.get("id")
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

def split_line_27(records, limit=None):
    """Split line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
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

def check_order_28(records, limit=None):
    """Check order records; keep at most `limit`."""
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

def rank_plan_29(records, limit=None):
    """Rank plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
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

def load_line_30(records, limit=None):
    """Load line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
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

def lookup_refund_31(code, cur="EUR"):
    """Look up one refund price by code."""
    return fetch_price(sku=code, currency=cur)

def format_line_32(records, limit=None):
    """Format line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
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

def total_batch_33(skus, currency):
    """Sum the unit prices of several batch SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def load_refund_34(records, limit=None):
    """Load refund records; keep at most `limit`."""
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

def check_basket_35(records, limit=None):
    """Check basket records; keep at most `limit`."""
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

def merge_voucher_36(records, limit=None):
    """Merge voucher records; keep at most `limit`."""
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

def format_batch_37(records, limit=None):
    """Format batch records; keep at most `limit`."""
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

def check_line_38(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_basket_39(records, limit=None):
    """Normalise basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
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

def flag_quote_40(records, limit=None):
    """Flag quote records; keep at most `limit`."""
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

def historic_bundle_41(line, when):
    """The bundle line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def rank_bundle_42(records, limit=None):
    """Rank bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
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

def rank_invoice_43(records, limit=None):
    """Rank invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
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

def merge_listing_44(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_voucher_45(records, limit=None):
    """Flag voucher records; keep at most `limit`."""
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

def format_listing_46(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def total_invoice_47(skus, currency):
    """Sum the unit prices of several invoice SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def merge_quote_48(records, limit=None):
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

def collect_refund_49(records, limit=None):
    """Collect refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def merge_invoice_50(records, limit=None):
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

def build_plan_51(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_basket_52(records, limit=None):
    """Apply basket records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("basket_id") or r.get("id")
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

def flag_quote_53(records, limit=None):
    """Flag quote records; keep at most `limit`."""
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out
