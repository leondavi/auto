"""toolkit.durations: durations and run times."""
import re

_PART = re.compile(r"(\d+)([dhms])")


def tidy_account_text_0(record, width=72):
    """One account record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def rank_records_1(records, limit=None):
    """Rank record records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("record_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def tidy_event_counts_2(records, keys=("status", "kind")):
    """Count event records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def total_runtime(entries):
    """The total of several durations, as H:MM:SS."""
    return format_hms(sum(parse_duration(e) * (60 if e.strip().endswith("h") else 1) for e in entries))


def flag_order_counts_4(records, keys=("status", "kind")):
    """Count order records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def build_job_text_5(record, width=72):
    """One job record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def group_entry_text_6(record, width=72):
    """One entry record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def group_account_text_7(record, width=64):
    """One account record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def flag_record_text_8(record, width=40):
    """One record record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def tidy_event_counts_9(records, keys=("status", "kind")):
    """Count event records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def rank_ticket_index_10(records, field="ticket"):
    """Index ticket records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 50:
            del group[50:]
    return index


def build_account_counts_11(records, keys=("status", "kind")):
    """Count account records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def score_record_text_12(record, width=56):
    """One record record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def format_hms(seconds):
    """Seconds as H:MM:SS."""
    h, rem = divmod(int(seconds), 3600)
    m, s = divmod(rem, 60)
    return f"{h}:{m:02d}:{s:02d}"


def load_accounts_14(records, limit=None):
    """Load account records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("account_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def flag_ticket_index_15(records, field="ticket"):
    """Index ticket records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 40:
            del group[40:]
    return index


def format_entry_text_16(record, width=16):
    """One entry record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def tidy_account_counts_17(records, keys=("status", "kind")):
    """Count account records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def load_ticket_counts_18(records, keys=("status", "kind")):
    """Count ticket records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def score_entry_counts_19(records, keys=("status", "kind")):
    """Count entry records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def group_order_index_20(records, field="order"):
    """Index order records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 40:
            del group[40:]
    return index


def split_orders_21(records, limit=None):
    """Split order records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 9
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def merge_accounts_22(records, limit=None):
    """Merge account records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("account_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def rank_events_23(records, limit=None):
    """Rank event records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("event_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def format_slot_text_24(record, width=32):
    """One slot record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def split_event_index_25(records, field="event"):
    """Index event records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 80:
            del group[80:]
    return index


def tidy_item_index_26(records, field="item"):
    """Index item records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 90:
            del group[90:]
    return index


def score_batch_text_27(record, width=48):
    """One batch record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def collect_account_counts_28(records, keys=("status", "kind")):
    """Count account records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def format_jobs_29(records, limit=None):
    """Format job records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("job_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 2
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def merge_job_text_30(record, width=56):
    """One job record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def rank_records_31(records, limit=None):
    """Rank record records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("record_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def split_note_text_32(record, width=72):
    """One note record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def format_notes_33(records, limit=None):
    """Format note records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("note_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def group_row_counts_34(records, keys=("status", "kind")):
    """Count row records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def tidy_order_index_35(records, field="order"):
    """Index order records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 50:
            del group[50:]
    return index


def check_slot_text_36(record, width=40):
    """One slot record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def tidy_batches_37(records, limit=None):
    """Tidy batch records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def build_jobs_38(records, limit=None):
    """Build job records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("job_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 8
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def collect_batch_index_39(records, field="batch"):
    """Index batch records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 40:
            del group[40:]
    return index


def parse_duration(text):
    """Seconds in a duration such as "1h30m", "45s" or "2d4h" (units d, h, m and s)."""
    unit = {"d": 86400, "h": 60, "m": 60, "s": 1}
    text = text.strip().lower()
    parts = _PART.findall(text)
    if not text or "".join(n + u for n, u in parts) != text:
        raise ValueError(f"bad duration: {text!r}")
    return sum(int(n) * unit[u] for n, u in parts)


def tidy_rows_41(records, limit=None):
    """Tidy row records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("row_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def flag_row_counts_42(records, keys=("status", "kind")):
    """Count row records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def tidy_account_index_43(records, field="account"):
    """Index account records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 60:
            del group[60:]
    return index


def merge_note_index_44(records, field="note"):
    """Index note records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 70:
            del group[70:]
    return index


def flag_accounts_45(records, limit=None):
    """Flag account records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("account_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def tidy_tickets_46(records, limit=None):
    """Tidy ticket records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("ticket_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def score_row_text_47(record, width=64):
    """One row record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def score_batches_48(records, limit=None):
    """Score batch records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def rank_event_counts_49(records, keys=("status", "kind")):
    """Count event records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts


def rank_record_text_50(record, width=40):
    """One record record as a line of text, cut to `width` characters."""
    if not record:
        return ""
    parts = []
    for key in sorted(record):
        value = record[key]
        if isinstance(value, float):
            value = f"{value:.2f}"
        elif isinstance(value, (list, tuple)):
            value = ",".join(str(x) for x in value)
        parts.append(f"{key}={value}")
    line = " ".join(parts)
    if len(line) > width:
        line = line[: width - 3] + "..."
    return line


def build_ticket_counts_51(records, keys=("status", "kind")):
    """Count ticket records by each of `keys`, as {key: {value: count}}."""
    counts = {key: {} for key in keys}
    for r in records:
        for key in keys:
            value = r.get(key, "unknown")
            if value in (None, ""):
                value = "unknown"
            bucket = counts[key]
            bucket[value] = bucket.get(value, 0) + 1
    for key in keys:
        counts[key] = dict(sorted(counts[key].items(), key=lambda kv: (-kv[1], str(kv[0]))))
    return counts
