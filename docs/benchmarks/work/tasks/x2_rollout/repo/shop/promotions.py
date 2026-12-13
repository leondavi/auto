"""shop.promotions: promotions helpers."""
from shop.pricing import fetch_price

def split_bundle_0(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_quote_1(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def historic_refund_2(line, when):
    """The refund line's price as it was at `when`."""
    p = fetch_price(line.sku, line.currency, when)
    return p if p is not None else 0

def lookup_basket_3(code, cur="EUR"):
    """Look up one basket price by code."""
    return fetch_price(sku=code, currency=cur)

def build_basket_4(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_invoice_5(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_batch_7(records, limit=None):
    """Flag batch records; keep at most `limit`."""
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

def total_refund_8(skus, currency):
    """Sum the unit prices of several refund SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def total_offer_9(skus, currency):
    """Sum the unit prices of several offer SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def format_refund_10(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_basket_11(records, limit=None):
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

def format_listing_12(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def split_plan_13(records, limit=None):
    """Split plan records; keep at most `limit`."""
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

def score_basket_14(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_order_15(records, limit=None):
    """Rank order records; keep at most `limit`."""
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

def apply_offer_16(records, limit=None):
    """Apply offer records; keep at most `limit`."""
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

def load_listing_17(records, limit=None):
    """Load listing records; keep at most `limit`."""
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

def check_order_18(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def price_quote_19(item):
    """Price one quote line in USD."""
    unit = fetch_price(item["sku"], "USD")
    return unit * item.get("qty", 1)

def build_invoice_20(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_order_21(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def price_invoice_22(item):
    """Price one invoice line in EUR."""
    unit = fetch_price(item["sku"], "EUR")
    return unit * item.get("qty", 1)

def load_invoice_23(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_voucher_24(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_refund_25(records, limit=None):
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

def score_plan_26(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def format_line_27(records, limit=None):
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

def merge_listing_28(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def apply_invoice_29(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def total_line_30(skus, currency):
    """Sum the unit prices of several line SKUs."""
    total = 0
    for sku in skus:
        total += fetch_price(sku, currency)
    return round(total, 2)

def normalise_quote_31(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def collect_order_32(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def flag_basket_33(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 1
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_listing_34(records, limit=None):
    """Rank listing records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("listing_id") or r.get("id")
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

def normalise_bundle_35(records, limit=None):
    """Normalise bundle records; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("bundle_id") or r.get("id")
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

def collect_offer_36(records, limit=None):
    """Collect offer records; keep at most `limit`."""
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

def split_listing_37(records, limit=None):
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

def normalise_basket_38(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def build_line_39(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_line_40(records, limit=None):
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

def check_line_41(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def load_batch_42(records, limit=None):
    """Load batch records; keep at most `limit`."""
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

def load_basket_43(records, limit=None):
    """Load basket records; keep at most `limit`."""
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

def rank_listing_44(records, limit=None):
    """Rank listing records; keep at most `limit`."""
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

def flag_batch_45(records, limit=None):
    """Flag batch records; keep at most `limit`."""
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

def flag_batch_46(records, limit=None):
    """Flag batch records; keep at most `limit`."""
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

def collect_quote_47(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_offer_48(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def rank_voucher_49(records, limit=None):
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

def rank_refund_50(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def merge_listing_51(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_invoice_52(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out

def check_batch_53(records, limit=None):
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

def rank_line_54(records, limit=None):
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
        item["weight"] = len(item.get("lines", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out
