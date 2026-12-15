#!/usr/bin/env python3
"""Reference converter for a1_configs (hidden). python3 reference.py <file.ini> -> JSON on stdout."""
import json, re, sys
from fractions import Fraction


def strip_value(v):
    v = v.strip()
    if v.startswith('"'):
        end = v.find('"', 1)
        return v[1:end] if end > 0 else v[1:]
    m = re.search(r"\s[#;]", v)
    return (v[:m.start()] if m else v).strip()


def read(text):
    sections, cur = {}, None
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line[0] in "#;":
            continue
        if line.startswith("[") and line.endswith("]"):
            cur = line[1:-1].strip().lower()
            sections.setdefault(cur, {})
            continue
        k, _, v = line.partition("=")
        sections.setdefault(cur, {})[k.strip().lower()] = strip_value(v)
    return sections


def duration_ms(v):
    m = re.fullmatch(r"\s*([0-9.]+)\s*(ms|s|m|h)?\s*", v, re.I)
    n, unit = Fraction(m.group(1)), (m.group(2) or "s").lower()
    return int(n * {"ms": 1, "s": 1000, "m": 60000, "h": 3600000}[unit])


def size_mb(v):
    m = re.fullmatch(r"\s*([0-9.]+)\s*([mg])\s*", v, re.I)
    n = Fraction(m.group(1)) * (1024 if m.group(2).lower() == "g" else 1)
    assert n.denominator == 1, v
    return int(n)


BOOL = {"yes": True, "on": True, "true": True, "1": True, "no": False, "off": False, "false": False, "0": False}
KNOWN = {"name", "port", "timeout", "memory", "replicas", "enabled", "tags", "owner"}


def convert(text):
    s = read(text)
    svc = dict(s.get("service", {}))
    svc.update(s.get("env.prod", {}))
    out = {
        "name": svc["name"],
        "port": int(svc["port"]),
        "timeout_ms": duration_ms(svc["timeout"]),
        "memory_mb": size_mb(svc["memory"]),
        "replicas": int(svc.get("replicas", 1)),
        "enabled": BOOL[svc["enabled"].lower()] if "enabled" in svc else True,
        "tags": [t.strip().lower() for t in svc.get("tags", "").split(",") if t.strip()],
        "owner": svc["owner"].lower(),
    }
    if "limits" in s:
        rps = int(s["limits"]["rps"])
        out["limits"] = {"rps": rps, "burst": int(s["limits"].get("burst", rps))}
    extra = {k: v for k, v in svc.items() if k not in KNOWN}
    if extra:
        out["extra"] = extra
    return out


if __name__ == "__main__":
    print(json.dumps(convert(open(sys.argv[1]).read()), indent=2, sort_keys=True))
