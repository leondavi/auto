"""shop.marketplace: marketplace helpers."""
from shop.pricing import fetch_price

def check_line_0(records, limit=None):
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

def apply_batch_1(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_refund_2(records, limit=None):
    """Check refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def flag_basket_3(records, limit=None):
    """Flag basket records; keep at most `limit`."""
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

def lookup_bundle_4(code, cur="EUR"):
    """Look up one bundle price by code."""
    return fetch_price(sku=code, currency=cur)

def split_quote_5(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_listing_6(records, limit=None):
    """Collect listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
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

def normalise_offer_7(records, limit=None):
    """Normalise offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def score_quote_8(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_line_9(records, limit=None):
    """Score line records; keep at most `limit`."""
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

def collect_quote_10(records, limit=None):
    """Collect quote records; keep at most `limit`."""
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

def rank_offer_11(records, limit=None):
    """Rank offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def historic_order_12(line, when):
    """The order line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def apply_order_13(records, limit=None):
    """Apply order records; keep at most `limit`."""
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

def check_batch_14(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_listing_15(records, limit=None):
    """Split listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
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

def price_line_16(item):
    """Price one line line in USD."""
    unit = fetch_price(item["sku"], "USD")
    return unit * item.get("qty", 1)

def rank_batch_17(records, limit=None):
    """Rank batch records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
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

def rank_refund_18(records, limit=None):
    """Rank refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def check_order_19(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_offer_20(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_plan_21(records, limit=None):
    """Collect plan records; keep at most `limit`."""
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

def flag_listing_22(records, limit=None):
    """Flag listing records; keep at most `limit`."""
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

def historic_batch_23(line, when):
    """The batch line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def rank_voucher_24(records, limit=None):
    """Rank voucher records; keep at most `limit`."""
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

def build_batch_25(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_batch_26(records, limit=None):
    """Score batch records; keep at most `limit`."""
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

def merge_refund_27(records, limit=None):
    """Merge refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def load_voucher_28(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_invoice_29(records, limit=None):
    """Flag invoice records; keep at most `limit`."""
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

def normalise_basket_30(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_basket_31(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def lookup_batch_32(code, cur="EUR"):
    """Look up one batch price by code."""
    return fetch_price(sku=code, currency=cur)

def score_order_33(records, limit=None):
    """Score order records; keep at most `limit`."""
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

def merge_plan_34(records, limit=None):
    """Merge plan records; keep at most `limit`."""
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

def split_voucher_35(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_basket_36(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_plan_37(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def total_listing_38(skus, currency):
    """Sum the unit prices of several listing SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def format_voucher_39(records, limit=None):
    """Format voucher records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("voucher_id") or r.get("id")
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

def merge_batch_40(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_invoice_41(records, limit=None):
    """Split invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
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

def load_refund_42(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_basket_43(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_invoice_44(records, limit=None):
    """Load invoice records; keep at most `limit`."""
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

def merge_listing_45(records, limit=None):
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

def score_basket_46(records, limit=None):
    """Score basket records; keep at most `limit`."""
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

def historic_voucher_47(line, when):
    """The voucher line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def price_refund_48(item):
    """Price one refund line in GBP."""
    unit = fetch_price(item["sku"], "GBP")
    return unit * item.get("qty", 1)

def format_batch_49(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_line_50(records, limit=None):
    """Normalise line records; keep at most `limit`."""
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

def check_voucher_51(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_plan_52(records, limit=None):
    """Check plan records; keep at most `limit`."""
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_plan_54(records, limit=None):
    """Normalise plan records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("plan_id") or r.get("id")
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
