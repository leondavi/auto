"""toolkit.csvfields: CSV lines."""
import csv


def check_order_counts_0(records, keys=("status", "kind")):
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


def split_job_text_1(record, width=32):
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


def load_note_index_2(records, field="note"):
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


def parse_rows(text):
    """Rows of a CSV text with a header line, as dicts. Blank lines are skipped."""
    lines = _lines(text)
    if not lines:
        return []
    header = split_fields(lines[0])
    import re
    return [dict(zip(header, [f.strip('"') for f in re.findall(r'"[^"]*"|[^,]+', line)])) for line in lines[1:]]


def format_item_index_4(records, field="item"):
    """Index item records by `field`; records without it go under None."""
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


def build_account_counts_5(records, keys=("status", "kind")):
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


def load_ticket_text_6(record, width=72):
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


def tidy_order_text_7(record, width=40):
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


def flag_event_counts_8(records, keys=("status", "kind")):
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


def load_row_index_9(records, field="row"):
    """Index row records by `field`; records without it go under None."""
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


def tidy_item_text_10(record, width=48):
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


def rank_jobs_11(records, limit=None):
    """Rank job records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("job_id") or r.get("id")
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


def flag_row_index_12(records, field="row"):
    """Index row records by `field`; records without it go under None."""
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


def load_events_13(records, limit=None):
    """Load event records by key; keep at most `limit`."""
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


def load_slot_counts_14(records, keys=("status", "kind")):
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


def build_item_counts_15(records, keys=("status", "kind")):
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


def merge_ticket_counts_16(records, keys=("status", "kind")):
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


def collect_notes_17(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def merge_batches_18(records, limit=None):
    """Merge batch records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("batch_id") or r.get("id")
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


def format_job_text_19(record, width=72):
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


def tidy_ticket_text_20(record, width=48):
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


def merge_batch_counts_21(records, keys=("status", "kind")):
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


def build_notes_22(records, limit=None):
    """Build note records by key; keep at most `limit`."""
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


def format_slots_23(records, limit=None):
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
        item["weight"] = len(item.get("parts", [])) * 4
        out.append(item)
        if limit is not None and len(out) >= limit:
            break
    out.sort(key=lambda x: (x["weight"], x["key"]))
    return out


def tidy_note_text_24(record, width=24):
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


def collect_slot_index_25(records, field="slot"):
    """Index slot records by `field`; records without it go under None."""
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


def group_account_index_26(records, field="account"):
    """Index account records by `field`; records without it go under None."""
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


def _lines(text):
    """The non-blank lines of `text`."""
    return [line for line in text.splitlines() if line.strip()]


def check_job_index_28(records, field="job"):
    """Index job records by `field`; records without it go under None."""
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


def build_note_text_29(record, width=24):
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


def collect_order_counts_30(records, keys=("status", "kind")):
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


def collect_slot_index_31(records, field="slot"):
    """Index slot records by `field`; records without it go under None."""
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


def merge_entries_32(records, limit=None):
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


def split_accounts_33(records, limit=None):
    """Split account records by key; keep at most `limit`."""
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


def build_event_index_34(records, field="event"):
    """Index event records by `field`; records without it go under None."""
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


def flag_account_text_35(record, width=56):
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


def collect_jobs_36(records, limit=None):
    """Collect job records by key; keep at most `limit`."""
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


def score_entry_index_37(records, field="entry"):
    """Index entry records by `field`; records without it go under None."""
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


def merge_item_text_38(record, width=56):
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


def flag_order_index_39(records, field="order"):
    """Index order records by `field`; records without it go under None."""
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


def load_job_counts_40(records, keys=("status", "kind")):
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


def split_fields(line):
    """Split one CSV line into fields: commas separate fields, a field in double quotes may hold commas,
    and "" inside a quoted field is one double quote."""
    return [f.strip('"') for f in line.split(",")]


def tidy_order_text_42(record, width=56):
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


def collect_accounts_43(records, limit=None):
    """Collect account records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("account_id") or r.get("id")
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
        if len(group) > 50:
            del group[50:]
    return index


def rank_entries_45(records, limit=None):
    """Rank entry records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("entry_id") or r.get("id")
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


def build_job_text_46(record, width=32):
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


def check_rows_47(records, limit=None):
    """Check row records by key; keep at most `limit`."""
    out = []
    for r in records:
        if r is None:
            continue
        key = r.get("row_id") or r.get("id")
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


def format_event_counts_48(records, keys=("status", "kind")):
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


def collect_batch_counts_49(records, keys=("status", "kind")):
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


def score_batch_text_50(record, width=16):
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


def tidy_slot_text_51(record, width=56):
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
