#!/usr/bin/env python3
"""Reference solution for x4_contracts, from the contract text alone (not from gen.py's specs).

    python3 reference.py <work-dir>     # writes REVIEW.md and sets the statuses in register.json

Reads each contract's numbered clauses, applies its signed amendments in order (a draft or proposed
amendment is skipped), then applies POLICY.md's six rules to the clauses that carry the terms.
"""
import json, os, re, sys

w = sys.argv[1]
EU = {"Austria", "Belgium", "Bulgaria", "Croatia", "Cyprus", "Czechia", "Denmark", "Estonia", "Finland", "France", "Germany",
      "Greece", "Hungary", "Ireland", "Italy", "Latvia", "Lithuania", "Luxembourg", "Malta", "the Netherlands", "Poland",
      "Portugal", "Romania", "Slovakia", "Slovenia", "Spain", "Sweden"}


def review(text):
    body, _, tail = text.partition("\n## Amendment No. 1\n")
    body = body.split("\n## Proposed Amendment")[0]
    clauses = dict(re.findall(r"^((?:\d+|[A-C])\.\d+) (.+)$", body, re.M))
    # amendments, in order; only the signed ones
    for block in re.split(r"\n(?=## )", "## Amendment No. 1\n" + tail if tail else ""):
        head = block.splitlines()[0] if block else ""
        if not head.startswith("## Amendment") or re.search(r"draft|proposed|not signed", head, re.I):
            continue
        for num, new in re.findall(r'(?:Clause|Paragraph) ((?:\d+|[A-C])\.\d+)(?: of Schedule [A-C])? is replaced by: "(.+)"', block):
            clauses[num] = new
    text_all = "\n".join(clauses.values())
    fee_m = re.search(r"pay an? (annual|monthly) fee of EUR ([\d,]+)", clauses["B.1"])
    fee = int(fee_m.group(2).replace(",", "")) * (12 if fee_m.group(1) == "monthly" else 1)
    v = []
    cap = next(c for c in clauses.values() if "the Supplier's" in c and ("aggregate liability" in c or "is not limited" in c))
    if "is not limited" not in cap:
        m = re.search(r"shall not exceed (?:\w+ \((\d+)\) times the annual fees|EUR ([\d,]+))", cap)
        limit = int(m.group(1)) * fee if m.group(1) else int(m.group(2).replace(",", ""))
        if limit < 2 * fee: v.append("P1")
    pay = int(re.search(r"Invoices are payable within \w+(?:-\w+)? \((\d+)\) days", text_all).group(1))
    if pay < 30: v.append("P2")
    renew = re.search(r"renews automatically.*?at least [\w -]+ \((\d+)\) days before", text_all)
    if renew and int(renew.group(1)) > 90: v.append("P3")
    loc = re.search(r"only in data centres located in (.+?)\.$", text_all, re.M).group(1)
    if loc.split(", ")[-1] not in EU: v.append("P4")
    law = re.search(r"governed by the laws of (.+?)\.$", text_all, re.M).group(1)
    if law not in ("Ireland", "the Netherlands"): v.append("P5")
    conv = re.search(r"^The (Customer|Supplier) may terminate this Agreement for convenience on [\w -]+ \((\d+)\) days", text_all, re.M)
    if not conv or conv.group(1) != "Customer" or int(conv.group(2)) > 90: v.append("P6")
    return fee, v


rows, reg = [], json.load(open(os.path.join(w, "register.json")))
for f in sorted(os.listdir(os.path.join(w, "contracts"))):
    name = f.removesuffix(".md")
    fee, v = review(open(os.path.join(w, "contracts", f)).read())
    rows.append(f"| {name} | {fee} | {', '.join(v) or 'none'} |")
    reg[name]["status"] = "rejected" if v else "approved"
with open(os.path.join(w, "REVIEW.md"), "w") as f:
    f.write("| Contract | Annual fee (EUR) | Violations |\n|---|---|---|\n" + "\n".join(rows) + "\n")
with open(os.path.join(w, "register.json"), "w") as f:
    json.dump(reg, f, indent=2)
    f.write("\n")
print("\n".join(rows))
