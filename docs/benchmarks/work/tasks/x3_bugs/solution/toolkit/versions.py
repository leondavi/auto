"""toolkit.versions: version numbers."""
from functools import cmp_to_key


def flag_batch_counts_0(records, keys=("status", "kind")):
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


def build_account_counts_1(records, keys=("status", "kind")):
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


def merge_entries_2(records, limit=None):
    """Merge entry records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("entry_id") or r.get("id")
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


def latest(versions):
    """The newest of several version strings."""
    return max(versions, key=cmp_to_key(compare_versions))


def format_batch_index_4(records, field="batch"):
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


def score_notes_5(records, limit=None):
    """Score note records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("note_id") or r.get("id")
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


def tidy_rows_6(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 6
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def rank_items_7(records, limit=None):
    """Rank item records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("item_id") or r.get("id")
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


def group_orders_8(records, limit=None):
    """Group order records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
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


def load_job_text_9(record, width=56):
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


def load_slots_10(records, limit=None):
    """Load slot records by key; keep at most `limit`."""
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


def merge_note_counts_11(records, keys=("status", "kind")):
    """Count note records by each of `keys`, as {key: {value: count}}."""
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


def collect_entry_counts_12(records, keys=("status", "kind")):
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


def rank_item_counts_13(records, keys=("status", "kind")):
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


def build_record_text_14(record, width=72):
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


def check_note_index_15(records, field="note"):
    """Index note records by `field`; records without it go under None."""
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


def merge_notes_16(records, limit=None):
    """Merge note records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("note_id") or r.get("id")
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


def rank_items_17(records, limit=None):
    """Rank item records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("item_id") or r.get("id")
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


def merge_ticket_counts_18(records, keys=("status", "kind")):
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


def score_item_counts_19(records, keys=("status", "kind")):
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


def merge_item_index_20(records, field="item"):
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


def flag_batch_text_21(record, width=32):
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


def format_event_text_22(record, width=24):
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


def group_items_23(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 3
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def format_order_counts_24(records, keys=("status", "kind")):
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


def check_ticket_counts_25(records, keys=("status", "kind")):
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


def format_events_26(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def build_orders_27(records, limit=None):
    """Build order records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("order_id") or r.get("id")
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


def check_slots_28(records, limit=None):
    """Check slot records by key; keep at most `limit`."""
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


def split_row_text_29(record, width=16):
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


def split_ticket_counts_30(records, keys=("status", "kind")):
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


def format_jobs_31(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 7
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def score_slot_counts_32(records, keys=("status", "kind")):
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


def load_slot_counts_33(records, keys=("status", "kind")):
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


def check_account_index_34(records, field="account"):
    """Index account records by `field`; records without it go under None."""
    index = {}
    for r in records:
        value = r.get(field)
        if isinstance(value, str):
            value = value.strip() or None
        index.setdefault(value, []).append(r)
    for value, group in index.items():
        group.sort(key=lambda r: str(r.get("id", "")))
        if len(group) > 20:
            del group[20:]
    return index


def flag_batch_index_35(records, field="batch"):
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


def split_account_text_36(record, width=16):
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


def flag_ticket_text_37(record, width=64):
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


def format_item_text_38(record, width=56):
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


def rank_account_text_39(record, width=72):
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


def rank_ticket_index_40(records, field="ticket"):
    """Index ticket records by `field`; records without it go under None."""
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


def score_order_text_41(record, width=32):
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


def build_account_counts_42(records, keys=("status", "kind")):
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


def rank_entry_text_43(record, width=16):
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


def group_note_index_44(records, field="note"):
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


def tidy_note_index_45(records, field="note"):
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


def compare_versions(a, b):
    """-1, 0 or 1 as version `a` is older than, the same as, or newer than `b`. Parts compare as numbers,
    and a missing part counts as 0: 1.10 is newer than 1.9, and 1.2 is the same as 1.2.0."""
    xs = [int(p) for p in a.split(".")]
    ys = [int(p) for p in b.split(".")]
    n = max(len(xs), len(ys))
    xs += [0] * (n - len(xs))
    ys += [0] * (n - len(ys))
    return (xs > ys) - (xs < ys)


def sort_versions(versions):
    """Version strings, oldest first."""
    return sorted(versions, key=cmp_to_key(compare_versions))


def score_entry_index_48(records, field="entry"):
    """Index entry records by `field`; records without it go under None."""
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


def score_notes_49(records, limit=None):
    """Score note records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("note_id") or r.get("id")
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


def flag_note_index_50(records, field="note"):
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


def merge_entries_51(records, limit=None):
    """Merge entry records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("entry_id") or r.get("id")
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
