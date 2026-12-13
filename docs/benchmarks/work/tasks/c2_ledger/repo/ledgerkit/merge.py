"""Merge statements into one ledger, dropping transactions imported twice."""


def key(t):
    return (t.source, t.date, t.amount, t.description, t.account)


def merge(statements):
    seen, out = set(), []
    for stmt in statements:
        for t in stmt:
            k = key(t)
            if k in seen:
                continue
            seen.add(k)
            out.append(t)
    return sorted(out, key=lambda t: (t.date, t.account, t.description))
