"""shop.catalog_sync: catalog sync helpers."""
from shop.pricing import fetch_price

def lookup_line_0(code, cur="EUR"):
    """Look up one line price by code."""
    return fetch_price(sku=code, currency=cur)

def flag_listing_1(records, limit=None):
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

def collect_bundle_2(records, limit=None):
    """Collect bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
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

def apply_quote_3(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_line_4(records, limit=None):
    """Collect line records; keep at most `limit`."""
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

def collect_refund_5(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def score_offer_6(records, limit=None):
    """Score offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def check_offer_7(records, limit=None):
    """Check offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def score_batch_8(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_offer_9(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_offer_10(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_offer_11(records, limit=None):
    """Flag offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def load_refund_12(records, limit=None):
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

def build_plan_13(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_order_14(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_invoice_15(records, limit=None):
    """Check invoice records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("invoice_id") or r.get("id")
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

def format_listing_16(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_line_17(records, limit=None):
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

def check_basket_18(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_refund_19(records, limit=None):
    """Build refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def build_basket_20(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def lookup_basket_21(code, cur="EUR"):
    """Look up one basket price by code."""
    return fetch_price(sku=code, currency=cur)

def merge_batch_22(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_listing_23(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_offer_24(records, limit=None):
    """Check offer records; keep at most `limit`."""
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

def score_refund_25(records, limit=None):
    """Score refund records; keep at most `limit`."""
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

def apply_refund_26(records, limit=None):
    """Apply refund records; keep at most `limit`."""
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

def split_order_27(records, limit=None):
    """Split order records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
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

def total_invoice_28(skus, currency):
    """Sum the unit prices of several invoice SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def check_batch_29(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_plan_30(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_refund_31(records, limit=None):
    """Apply refund records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("refund_id") or r.get("id")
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

def historic_voucher_32(line, when):
    """The voucher line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def flag_offer_33(records, limit=None):
    """Flag offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def flag_quote_34(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_offer_35(records, limit=None):
    """Flag offer records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("offer_id") or r.get("id")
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

def score_order_36(records, limit=None):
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

def rank_batch_37(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_invoice_38(records, limit=None):
    """Apply invoice records; keep at most `limit`."""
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_voucher_40(records, limit=None):
    """Normalise voucher records; keep at most `limit`."""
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

def check_refund_41(records, limit=None):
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

def apply_batch_42(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_quote_43(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def normalise_quote_44(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_batch_45(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_quote_46(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_invoice_47(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_invoice_48(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_refund_49(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_basket_50(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_line_51(records, limit=None):
    """Build line records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("line_id") or r.get("id")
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

def split_listing_52(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_bundle_53(records, limit=None):
    """Check bundle records; keep at most `limit`."""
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

def apply_refund_54(records, limit=None):
    """Apply refund records; keep at most `limit`."""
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
