"""toolkit.intervals: busy time from bookings."""


def group_row_text_0(record, width=56):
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


def split_order_index_1(records, field="order"):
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


def merge_event_text_2(record, width=24):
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


def busy_report(bookings):
    """Merged busy blocks and total busy minutes, from (start_minute, end_minute) bookings."""
    blocks = merge_intervals(sorted(bookings))
    return {"blocks": blocks, "busy_minutes": _minutes(blocks)}


def rank_event_index_4(records, field="event"):
    """Index event records by `field`; records without it go under None."""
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


def load_job_counts_5(records, keys=("status", "kind")):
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


def flag_events_6(records, limit=None):
    """Flag event records by key; keep at most `limit`."""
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


def group_items_7(records, limit=None):
    """Group item records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("item_id") or r.get("id")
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


def collect_order_counts_8(records, keys=("status", "kind")):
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


def load_event_text_9(record, width=32):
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


def collect_entries_10(records, limit=None):
    """Collect entry records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("entry_id") or r.get("id")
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


def collect_event_text_11(record, width=24):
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


def collect_rows_12(records, limit=None):
    """Collect row records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("row_id") or r.get("id")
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


def tidy_slots_13(records, limit=None):
    """Tidy slot records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("slot_id") or r.get("id")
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


def score_accounts_14(records, limit=None):
    """Score account records by key; keep at most `limit`."""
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


def tidy_record_index_15(records, field="record"):
    """Index record records by `field`; records without it go under None."""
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


def build_job_text_16(record, width=24):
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


def format_jobs_17(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def split_batch_text_18(record, width=40):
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


def group_note_text_19(record, width=16):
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


def check_order_counts_20(records, keys=("status", "kind")):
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


def collect_item_counts_21(records, keys=("status", "kind")):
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


def merge_ticket_text_22(record, width=16):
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


def rank_record_counts_23(records, keys=("status", "kind")):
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


def _minutes(blocks):
    """Total length of non-overlapping blocks."""
    return sum(e - s for s, e in blocks)


def load_event_text_25(record, width=64):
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


def load_item_text_26(record, width=40):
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


def load_job_counts_27(records, keys=("status", "kind")):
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


def load_record_text_28(record, width=24):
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


def rank_row_index_29(records, field="row"):
    """Index row records by `field`; records without it go under None."""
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


def merge_item_text_30(record, width=64):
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


def load_item_index_31(records, field="item"):
    """Index item records by `field`; records without it go under None."""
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


def group_ticket_text_32(record, width=48):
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


def format_slot_text_33(record, width=64):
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


def collect_job_text_34(record, width=64):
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


def group_row_index_35(records, field="row"):
    """Index row records by `field`; records without it go under None."""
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


def split_ticket_counts_36(records, keys=("status", "kind")):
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


def group_events_37(records, limit=None):
    """Group event records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("event_id") or r.get("id")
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


def split_ticket_counts_38(records, keys=("status", "kind")):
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


def rank_entry_counts_39(records, keys=("status", "kind")):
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


def check_entry_text_40(record, width=48):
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


def check_batch_index_41(records, field="batch"):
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


def rank_event_text_42(record, width=64):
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


def tidy_entry_text_43(record, width=56):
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


def rank_item_index_44(records, field="item"):
    """Index item records by `field`; records without it go under None."""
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


def tidy_record_text_45(record, width=24):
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


def rank_event_index_46(records, field="event"):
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


def score_entry_text_47(record, width=24):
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


def merge_intervals(intervals):
    """Merge overlapping or touching (start, end) intervals, in any order; the result is sorted by start."""
    out = []
    for s, e in intervals:
        if out and s <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], e))
        else:
            out.append((s, e))
    return out


def collect_notes_49(records, limit=None):
    """Collect note records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("note_id") or r.get("id")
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


def collect_slot_counts_50(records, keys=("status", "kind")):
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


def rank_event_counts_51(records, keys=("status", "kind")):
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
