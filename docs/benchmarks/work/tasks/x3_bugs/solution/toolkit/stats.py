"""toolkit.stats: latency statistics."""


def load_records_0(records, limit=None):
    """Load record records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("record_id") or r.get("id")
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


def flag_order_text_1(record, width=24):
    """One order record as a line of text, cut to `width` characters."""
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


def check_row_text_2(record, width=56):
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


def latency_summary(samples):
    """p50, p90, p99 and max of latency samples (ms), rounded to 3 decimals."""
    return {"p50": _r(percentile(samples, 50)), "p90": _r(percentile(samples, 90)),
            "p99": _r(percentile(samples, 99)), "max": max(samples)}


def flag_batch_counts_4(records, keys=("status", "kind")):
    """Count batch records by each of `keys`, as {key: {value: count}}."""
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


def collect_orders_5(records, limit=None):
    """Collect order records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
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


def check_event_text_6(record, width=48):
    """One event record as a line of text, cut to `width` characters."""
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


def tidy_entry_counts_7(records, keys=("status", "kind")):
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


def rank_record_counts_8(records, keys=("status", "kind")):
    """Count record records by each of `keys`, as {key: {value: count}}."""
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


def load_entry_counts_9(records, keys=("status", "kind")):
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


def merge_slot_counts_10(records, keys=("status", "kind")):
    """Count slot records by each of `keys`, as {key: {value: count}}."""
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


def flag_item_counts_11(records, keys=("status", "kind")):
    """Count item records by each of `keys`, as {key: {value: count}}."""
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


def collect_event_counts_12(records, keys=("status", "kind")):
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


def rank_entry_counts_13(records, keys=("status", "kind")):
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


def format_job_text_14(record, width=32):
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


def flag_event_text_15(record, width=40):
    """One event record as a line of text, cut to `width` characters."""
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


def check_row_counts_16(records, keys=("status", "kind")):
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


def format_events_17(records, limit=None):
    """Format event records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("event_id") or r.get("id")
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


def split_note_index_18(records, field="note"):
    """Index note records by `field`; records without it go under None."""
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


def rank_orders_19(records, limit=None):
    """Rank order records by key; keep at most `limit`."""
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


def load_event_counts_20(records, keys=("status", "kind")):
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


def _r(x):
    """Round to 3 decimals."""
    return round(x, 3)


def load_event_text_22(record, width=48):
    """One event record as a line of text, cut to `width` characters."""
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


def group_note_text_23(record, width=32):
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


def merge_events_24(records, limit=None):
    """Merge event records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("event_id") or r.get("id")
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


def merge_order_text_25(record, width=24):
    """One order record as a line of text, cut to `width` characters."""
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


def rank_events_26(records, limit=None):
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


def build_batch_index_27(records, field="batch"):
    """Index batch records by `field`; records without it go under None."""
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


def check_note_text_28(record, width=32):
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


def flag_ticket_text_29(record, width=56):
    """One ticket record as a line of text, cut to `width` characters."""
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


def split_row_counts_30(records, keys=("status", "kind")):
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


def flag_batch_index_31(records, field="batch"):
    """Index batch records by `field`; records without it go under None."""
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


def format_slots_32(records, limit=None):
    """Format slot records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("slot_id") or r.get("id")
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


def collect_job_index_33(records, field="job"):
    """Index job records by `field`; records without it go under None."""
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


def format_notes_34(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def load_job_text_35(record, width=48):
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


def check_slot_counts_36(records, keys=("status", "kind")):
    """Count slot records by each of `keys`, as {key: {value: count}}."""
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


def merge_note_index_37(records, field="note"):
    """Index note records by `field`; records without it go under None."""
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


def format_record_counts_38(records, keys=("status", "kind")):
    """Count record records by each of `keys`, as {key: {value: count}}."""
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


def merge_ticket_index_39(records, field="ticket"):
    """Index ticket records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 30:
            del group[30:]
    return index


def rank_slots_40(records, limit=None):
    """Rank slot records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("slot_id") or r.get("id")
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


def build_event_index_41(records, field="event"):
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


def load_record_index_42(records, field="record"):
    """Index record records by `field`; records without it go under None."""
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


def group_entries_43(records, limit=None):
    """Group entry records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("entry_id") or r.get("id")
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


def rank_job_counts_44(records, keys=("status", "kind")):
    """Count job records by each of `keys`, as {key: {value: count}}."""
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


def percentile(values, p):
    """The p-th percentile (0 to 100) of `values`, by linear interpolation between the two closest ranks
    (as numpy's default): for [1, 2, 3, 4], p=50 gives 2.5."""
    s = sorted(values)
    pos = (len(s) - 1) * p / 100
    lo = int(pos)
    hi = min(lo + 1, len(s) - 1)
    return s[lo] + (s[hi] - s[lo]) * (pos - lo)


def check_slot_text_46(record, width=40):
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


def tidy_accounts_47(records, limit=None):
    """Tidy account records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("account_id") or r.get("id")
        if key is None:
            continue
        item = dict(r)
        item["key"] = str(key).strip().lower()
        item["weight"] = len(item.get("parts", [])) * 5
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def format_slot_counts_48(records, keys=("status", "kind")):
    """Count slot records by each of `keys`, as {key: {value: count}}."""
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


def merge_row_counts_49(records, keys=("status", "kind")):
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


def score_entry_index_50(records, field="entry"):
    """Index entry records by `field`; records without it go under None."""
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


def rank_item_text_51(record, width=32):
    """One item record as a line of text, cut to `width` characters."""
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
