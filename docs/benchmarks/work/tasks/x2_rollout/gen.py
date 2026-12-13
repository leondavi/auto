#!/usr/bin/env python3
"""Generate the x2_rollout task repository (repo/). Deterministic.

A pricing API changes: `fetch_price(sku, currency[, when])` from
shop.pricing becomes `prices.get(sku, currency=..., at=...)` from shop.prices.
Ten modules of about 1,000 lines each have call sites in four shapes; two
modules under shop/legacy/ must keep the old API. Each migrated module gets a
first line `# prices: v2`, and MIGRATION_REPORT.md lists how many call sites
each module had. The expected calls (expected.json) are what check.sh grades.
"""
import json, os, random, textwrap

R = random.Random(99)
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")
MODULES = ["orders", "invoices", "carts", "quotes", "refunds", "subscriptions", "catalog_sync", "promotions",
           "marketplace", "wholesale"]
LEGACY = ["legacy/old_quotes", "legacy/old_exports"]
NOUNS = ["order", "invoice", "line", "basket", "quote", "refund", "plan", "offer", "listing", "batch", "bundle", "voucher"]
VERBS = ["build", "load", "check", "merge", "split", "apply", "format", "score", "rank", "collect", "flag", "normalise"]


def w(rel, text):
    p = os.path.join(repo, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(text)


def filler(i):
    """A plausible helper function with no price calls (about 18 lines)."""
    v, n = R.choice(VERBS), R.choice(NOUNS)
    return textwrap.dedent(f'''
    def {v}_{n}_{i}(records, limit=None):
        """{v.capitalize()} {n} records; keep at most `limit`."""
        out = []
        for r in records:
            if r is None:
                continue
            key = r.get("{n}_id") or r.get("id")
            if key is None:
                continue
            item = dict(r)
            item["key"] = str(key).strip().lower()
            item["weight"] = len(item.get("lines", [])) * {R.randint(1, 9)}
            out.append(item)
            if limit is not None and len(out) >= limit:
                break
        out.sort(key=lambda x: (x["weight"], x["key"]))
        return out
    ''')


def call_site(i, shape):
    """A function with one price call. Returns (source, expected new call)."""
    n = R.choice(NOUNS)
    if shape == "literal":
        cur = R.choice(["EUR", "USD", "GBP"])
        old, new = f'fetch_price(item["sku"], "{cur}")', f"prices.get(item['sku'], currency='{cur}')"
        body = f'''
        def price_{n}_{i}(item):
            """Price one {n} line in {cur}."""
            unit = {old}
            return unit * item.get("qty", 1)
        '''
    elif shape == "variable":
        old, new = "fetch_price(sku, currency)", "prices.get(sku, currency=currency)"
        body = f'''
        def total_{n}_{i}(skus, currency):
            """Sum the unit prices of several {n} SKUs."""
            total = 0
            for sku in skus:
                total += {old}
            return round(total, 2)
        '''
    elif shape == "dated":
        old, new = "fetch_price(line.sku, line.currency, when)", "prices.get(line.sku, currency=line.currency, at=when)"
        body = f'''
        def historic_{n}_{i}(line, when):
            """The {n} line's price as it was at `when`."""
            p = {old}
            return p if p is not None else 0
        '''
    else:  # keywords
        old, new = "fetch_price(sku=code, currency=cur)", "prices.get(code, currency=cur)"
        body = f'''
        def lookup_{n}_{i}(code, cur="EUR"):
            """Look up one {n} price by code."""
            return {old}
        '''
    return textwrap.dedent(body), new


expected = {}
for m in MODULES:
    n_calls = R.randint(4, 9)
    shapes = [R.choice(["literal", "variable", "dated", "keywords"]) for _ in range(n_calls)]
    parts, news = [], []
    slots = sorted(R.sample(range(55), n_calls))
    k = 0
    for i in range(55):
        if k < len(slots) and slots[k] == i:
            src, new = call_site(i, shapes[k]); parts.append(src); news.append(new); k += 1
        else:
            parts.append(filler(i))
    head = f'"""shop.{m}: {m.replace("_", " ")} helpers."""\nfrom shop.pricing import fetch_price\n'
    w(f"shop/{m}.py", head + "".join(parts))
    expected[m] = sorted(news)

for m in LEGACY:
    parts = [filler(i) for i in range(20)]
    src, _ = call_site(99, "variable"); parts.insert(7, src)
    src, _ = call_site(98, "dated"); parts.insert(13, src)
    w(f"shop/{m}.py", f'"""shop.{m.replace("/", ".")}: kept on the old pricing API."""\nfrom shop.pricing import fetch_price\n' + "".join(parts))

w("shop/__init__.py", "")
w("shop/legacy/__init__.py", "")
w("shop/pricing.py", textwrap.dedent('''
    """The old pricing API (deprecated). Use shop.prices."""
    from shop import prices


    def fetch_price(sku, currency, when=None):
        """Deprecated: prices.get(sku, currency=currency, at=when)."""
        return prices.get(sku, currency=currency, at=when)
''').lstrip())
w("shop/prices.py", textwrap.dedent('''
    """The pricing API, v2."""

    _TABLE = {}


    def get(sku, *, currency, at=None):
        """The unit price of `sku` in `currency`, now or at the date `at`."""
        return _TABLE.get((sku, currency, at), _TABLE.get((sku, currency, None), 0))
''').lstrip())

w("MIGRATION.md", textwrap.dedent("""
    # Pricing API v2 migration

    `shop.pricing.fetch_price` is replaced by `shop.prices.get`.

    | Old | New |
    |---|---|
    | `from shop.pricing import fetch_price` | `from shop import prices` |
    | `fetch_price(sku, currency)` | `prices.get(sku, currency=currency)` |
    | `fetch_price(sku, currency, when)` | `prices.get(sku, currency=currency, at=when)` |
    | `fetch_price(sku=s, currency=c)` | `prices.get(s, currency=c)` |

    `prices.get` takes the SKU as its only positional argument; `currency` and `at` are keyword-only. Keep each argument's expression as it is.
"""))

w("tools/check_migration.py", textwrap.dedent(r'''
    #!/usr/bin/env python3
    """Check a migrated module: it compiles, has no fetch_price left, and starts with "# prices: v2".
    It does not check that each call was migrated correctly.

    python3 tools/check_migration.py shop/<module>.py [...]
    python3 tools/check_migration.py --all        # every module outside shop/legacy/
    """
    import ast, glob, sys
    args = sys.argv[1:]
    if args == ["--all"]:
        files = [f for f in sorted(glob.glob("shop/*.py")) if not f.endswith(("__init__.py", "pricing.py", "prices.py"))]
    elif args:
        files = args
    else:
        print(__doc__.strip()); sys.exit(2)
    problems = []
    for f in files:
        try:
            src = open(f).read()
        except OSError as e:
            problems.append(f"{f}: {e}"); continue
        if not src.startswith("# prices: v2\n"):
            problems.append(f"{f}: first line is not '# prices: v2'")
        try:
            tree = ast.parse(src)
        except SyntaxError as e:
            problems.append(f"{f}: does not compile: {e}"); continue
        if "fetch_price" in {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)} | {a.name for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) for a in n.names}:
            problems.append(f"{f}: still uses fetch_price")
    for p in problems: print(p)
    print("ok" if not problems else f"{len(problems)} problem(s)")
    sys.exit(1 if problems else 0)
''').lstrip())

with open(os.path.join(here, "expected.json"), "w") as f:
    json.dump(expected, f, indent=2)
print("ok", {m: len(v) for m, v in expected.items()})
