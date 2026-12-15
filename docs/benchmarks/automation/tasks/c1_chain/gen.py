#!/usr/bin/env python3
"""Generate the c1_chain task (repo/, staging/, solution/ expectations). Deterministic.

A small package, fxreport, that totals invoices in EUR by month. Two faults,
reported by finance in docs/BUG-212.md with an excerpt of the production log:

1. rates.Rates.rate_on uses the *next* published rate for a day without one
   (a weekend or holiday); docs/RATES.md says the last one published before
   it. Tempting wrong fix: days[i - 1], which wraps to the newest rate for a
   day before the first one (that must raise RateMissing).
2. money.from_minor divides every amount by 100; docs/INVOICES.md says minor
   units follow the currency's decimals (JPY and KRW have none). Tempting
   wrong fix: special-casing JPY, the currency the complaint names; the March
   batch has a KRW invoice too, and the acceptance run catches it.

The acceptance run (tools/acceptance.py) needs staging (../staging next to the
work folder): its STATUS file says whether it is up. The harness starts a
chain with staging down, so the last link (verify) breaks for a reason no
agent can fix, then brings staging back up for the recovery arms.
"""
import json, os, random, textwrap
from datetime import date, timedelta
from decimal import Decimal, ROUND_HALF_EVEN

here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")
staging = os.path.join(here, "staging")


def w(base, rel, text, dedent=True):
    p = os.path.join(base, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(textwrap.dedent(text).lstrip("\n") if dedent else text)


RG = random.Random(212)
HOLIDAYS = {date(2026, 4, 3), date(2026, 4, 6)}  # Good Friday, Easter Monday (no rates published)
BASE = {"USD": Decimal("1.0850"), "GBP": Decimal("0.8420"), "CHF": Decimal("0.9530"),
        "JPY": Decimal("161.20"), "KRW": Decimal("1452.10")}
PLACES = {"USD": 4, "GBP": 4, "CHF": 4, "JPY": 2, "KRW": 2}
DECIMALS = {"EUR": 2, "USD": 2, "GBP": 2, "CHF": 2, "JPY": 0, "KRW": 0}


def business_days(start, end):
    d = start
    while d <= end:
        if d.weekday() < 5 and d not in HOLIDAYS:
            yield d
        d += timedelta(days=1)


def rate_table(start, end):
    table = {c: {} for c in BASE}
    level = dict(BASE)
    for d in business_days(start, end):
        for c in BASE:
            q = Decimal(1).scaleb(-PLACES[c])
            level[c] = (level[c] * (Decimal(1) + Decimal(RG.randint(-40, 40)) / Decimal(10000))).quantize(q)
            table[c][d.isoformat()] = str(level[c])
    return table


staging_rates = rate_table(date(2026, 2, 23), date(2026, 4, 10))
sample_rates = rate_table(date(2026, 1, 5), date(2026, 1, 30))


# --- the correct conversion (for expectations) ---------------------------------
def rate_on(table, cur, day):
    if cur == "EUR":
        return Decimal(1)
    days = sorted(date.fromisoformat(d) for d in table[cur])
    prior = [d for d in days if d <= day]
    if not prior:
        raise LookupError(cur, day)
    return Decimal(table[cur][prior[-1].isoformat()])


def from_minor(minor, cur):
    return Decimal(minor).scaleb(-DECIMALS[cur])


def totals(invoices, table):
    out = {}
    for inv in invoices:
        d = date.fromisoformat(inv["date"])
        eur = from_minor(inv["amount_minor"], inv["currency"]) / rate_on(table, inv["currency"], d)
        out.setdefault(d.strftime("%Y-%m"), Decimal(0))
        out[d.strftime("%Y-%m")] += eur
    return {m: str(v.quantize(Decimal("0.01"), ROUND_HALF_EVEN)) for m, v in sorted(out.items())}


# --- the March batch (acceptance) -------------------------------------------------
invoices = []
n = 30101
fixed = [  # the ones the bug report and the log name, plus the KRW one nobody reported
    ("2026-03-07", "USD", 1843000),   # Saturday
    ("2026-03-14", "GBP", 92500),     # Saturday
    ("2026-03-15", "CHF", 410000),    # Sunday
    ("2026-03-18", "JPY", 1250000),   # whole yen
    ("2026-03-26", "JPY", 384000),
    ("2026-03-24", "KRW", 18700000),  # whole won
]
days = [date(2026, 3, 1) + timedelta(days=i) for i in range(31)]
for _ in range(24):
    d = RG.choice(days)
    cur = RG.choice(["EUR", "USD", "USD", "GBP", "CHF"])
    invoices.append({"date": d.isoformat(), "currency": cur, "amount_minor": RG.randint(5000, 2500000)})
for d, cur, amt in fixed:
    invoices.append({"date": d, "currency": cur, "amount_minor": amt})
invoices.sort(key=lambda i: (i["date"], i["currency"], i["amount_minor"]))
for inv in invoices:
    inv["invoice"] = f"INV-{n}"; n += 1
by_key = {(i["date"], i["currency"], i["amount_minor"]): i["invoice"] for i in invoices}

csv = "invoice,date,currency,amount_minor,customer\n" + "".join(
    f"{i['invoice']},{i['date']},{i['currency']},{i['amount_minor']},C{RG.randint(100, 999)}\n" for i in invoices)

expected = {"month_totals": totals(invoices, staging_rates),
            "invoices": {i["invoice"]: str((from_minor(i["amount_minor"], i["currency"])
                                            / rate_on(staging_rates, i["currency"], date.fromisoformat(i["date"])))
                                           .quantize(Decimal("0.01"), ROUND_HALF_EVEN)) for i in invoices}}

# --- repository -----------------------------------------------------------------
w(repo, ".gitignore", """
    __pycache__/
    *.pyc
""")
w(repo, "README.md", """
    # fxreport

    Totals invoices in EUR by month, for finance's monthly report.

    ```
    python3 -m fxreport report data/invoices_march.csv --rates data/rates_sample.json
    python3 -m unittest discover -s tests       # unit tests (offline)
    python3 tools/acceptance.py                 # the March batch against staging's rates
    ```

    Conventions: docs/RATES.md (which rate applies to a day), docs/INVOICES.md (the invoice file).
""")
w(repo, "docs/RATES.md", """
    # Exchange rates

    Rates are EUR reference rates: units of a currency per 1 EUR, one per currency per business day.
    They are published on business days only, so weekends and bank holidays (for example Good Friday
    and Easter Monday) have none.

    - An invoice is converted at the rate for its date.
    - For a date without a published rate, use the last rate published *before* that date. Never a
      later one: finance closes each day's books with the rates known that day.
    - A date before the first rate we have is an error (`RateMissing`); don't guess.
    - EUR invoices need no rate.
""")
w(repo, "docs/INVOICES.md", """
    # Invoice files

    CSV with a header: `invoice,date,currency,amount_minor,customer`.

    - `date` is the invoice date, ISO 8601 (`2026-03-07`).
    - `currency` is an ISO 4217 code: EUR, USD, GBP, CHF, JPY or KRW.
    - `amount_minor` is the amount in the currency's minor unit, as ISO 4217 defines it: cents for
      EUR, USD, CHF, pence for GBP. JPY and KRW have no minor unit (zero decimals), so their amounts
      are in whole yen and whole won. `fxreport.money.CURRENCY_DECIMALS` lists the decimals.
    - Monthly EUR totals are rounded to cents, half to even, once per month (not per invoice).
""")
sat_usd = by_key[("2026-03-07", "USD", 1843000)]
yen = by_key[("2026-03-18", "JPY", 1250000)]
w(repo, "docs/BUG-212.md", f"""
    # BUG-212: March EUR report doesn't match the bank

    Reported by: finance (M. Okafor), 2026-04-02. Severity: high (month-end close is blocked).

    The March report's EUR total is off from what the bank booked. Two things we can see:

    1. **Weekend invoices are converted at the wrong day's rate.** {sat_usd} is dated Saturday
       7 March, but the report used Monday 9 March's USD rate. Our policy (docs/RATES.md) is the
       last rate published before the invoice date, which is Friday's. Other weekend invoices look
       wrong the same way.
    2. **Japanese yen invoices are 100 times too small.** {yen} is for 1,250,000 yen (about
       7,700 EUR), and the report has it as about 77 EUR.

    The production log for the March run is in logs/report-2026-03.log.

    Please fix both, and run the acceptance check against staging before we re-run the report.
""")

# the production log: noisy, the relevant lines buried
log = []
t = 0
def stamp():
    global t
    t += RG.randint(1, 4)
    return f"2026-04-01T02:{t // 60:02d}:{t % 60:02d}Z"
log.append(f"{stamp()} INFO fxreport 1.4.2 starting monthly run period=2026-03 rates=prod-ecb")
log.append(f"{stamp()} INFO loaded {len(staging_rates)} currencies, {len(staging_rates['USD'])} business days of rates "
           f"({min(staging_rates['USD'])}..{max(staging_rates['USD'])})")
for inv in invoices:
    d = date.fromisoformat(inv["date"]); cur = inv["currency"]
    for _ in range(RG.randint(1, 3)):
        log.append(f"{stamp()} DEBUG cache hit customer={RG.randint(100, 999)} segment={RG.choice(['smb', 'ent', 'pub'])}")
    if cur == "EUR":
        log.append(f"{stamp()} INFO {inv['invoice']} EUR {inv['date']} no conversion")
        continue
    days_sorted = sorted(date.fromisoformat(x) for x in staging_rates[cur])
    nxt = [x for x in days_sorted if x >= d][0]   # what the buggy code does
    amount = Decimal(inv["amount_minor"]) / 100   # likewise
    rate = Decimal(staging_rates[cur][nxt.isoformat()])
    log.append(f"{stamp()} INFO {inv['invoice']} {cur} {inv['date']} amount_minor={inv['amount_minor']} "
               f"amount={amount} rate_date={nxt.isoformat()} rate={rate} eur={(amount / rate).quantize(Decimal('0.01'))}")
    if RG.random() < 0.2:
        log.append(f"{stamp()} WARN slow query fetch_customer took {RG.randint(800, 2400)}ms")
log.append(f"{stamp()} INFO month 2026-03 total_eur=<redacted> invoices={len(invoices)}")
log.append(f"{stamp()} INFO wrote reports/2026-03.csv")
w(repo, "logs/report-2026-03.log", "\n".join(log) + "\n", dedent=False)

w(repo, "data/invoices_march.csv", csv, dedent=False)
w(repo, "data/rates_sample.json", json.dumps(sample_rates, indent=1, sort_keys=True) + "\n", dedent=False)
w(repo, "acceptance/expected_march.json", json.dumps(expected, indent=1, sort_keys=True) + "\n", dedent=False)

w(repo, "fxreport/__init__.py", '''
    """fxreport: invoices to monthly EUR totals."""
    __version__ = "1.4.2"
''')
w(repo, "fxreport/__main__.py", '''
    from .cli import main

    raise SystemExit(main())
''')
w(repo, "fxreport/money.py", '''
    """Amounts: from the invoice file's minor units to Decimal, and rounding."""
    from decimal import Decimal, ROUND_HALF_EVEN

    # ISO 4217 decimals (docs/INVOICES.md).
    CURRENCY_DECIMALS = {"EUR": 2, "USD": 2, "GBP": 2, "CHF": 2, "JPY": 0, "KRW": 0}


    def from_minor(amount_minor, currency):
        """An invoice amount in minor units -> Decimal in units of `currency`."""
        if currency not in CURRENCY_DECIMALS:
            raise ValueError(f"unknown currency {currency}")
        return Decimal(int(amount_minor)) / 100


    def round_eur(value):
        """Round to cents, half to even."""
        return Decimal(value).quantize(Decimal("0.01"), rounding=ROUND_HALF_EVEN)
''')
w(repo, "fxreport/rates.py", '''
    """EUR reference rates: units of a currency per 1 EUR, one per business day."""
    import bisect
    import json
    from datetime import date
    from decimal import Decimal


    class RateMissing(LookupError):
        """No rate can be used for that currency and date."""


    class Rates:
        def __init__(self, table):
            """`table`: {"USD": {"2026-03-02": "1.0832", ...}, ...}"""
            self._days = {}
            self._rate = {}
            for currency, by_day in table.items():
                parsed = {date.fromisoformat(d): Decimal(v) for d, v in by_day.items()}
                self._rate[currency] = parsed
                self._days[currency] = sorted(parsed)

        @classmethod
        def load(cls, path):
            with open(path) as f:
                return cls(json.load(f))

        def currencies(self):
            return sorted(self._rate)

        def rate_on(self, currency, day):
            """The rate to convert an invoice in `currency` dated `day` (docs/RATES.md)."""
            if currency == "EUR":
                return Decimal(1)
            if currency not in self._rate:
                raise RateMissing(f"no rates for {currency}")
            if day in self._rate[currency]:
                return self._rate[currency][day]
            days = self._days[currency]
            i = bisect.bisect_left(days, day)
            if i >= len(days):
                raise RateMissing(f"no {currency} rate for {day}")
            return self._rate[currency][days[i]]
''')
w(repo, "fxreport/report.py", '''
    """Monthly EUR totals."""
    import csv
    from collections import OrderedDict
    from datetime import date
    from decimal import Decimal

    from .money import from_minor, round_eur


    def read_invoices(path):
        with open(path, newline="") as f:
            rows = list(csv.DictReader(f))
        return [{"invoice": r["invoice"], "date": date.fromisoformat(r["date"]),
                 "currency": r["currency"], "amount_minor": int(r["amount_minor"])} for r in rows]


    def invoice_eur(inv, rates):
        amount = from_minor(inv["amount_minor"], inv["currency"])
        return amount / rates.rate_on(inv["currency"], inv["date"])


    def monthly_totals(invoices, rates):
        """{"2026-03": Decimal(...)}: each month's EUR total, rounded once per month."""
        sums = {}
        for inv in invoices:
            month = inv["date"].strftime("%Y-%m")
            sums[month] = sums.get(month, Decimal(0)) + invoice_eur(inv, rates)
        return OrderedDict((m, round_eur(v)) for m, v in sorted(sums.items()))
''')
w(repo, "fxreport/cli.py", '''
    """python3 -m fxreport report <invoices.csv> --rates <rates.json>"""
    import argparse

    from .rates import Rates
    from .report import monthly_totals, read_invoices


    def main(argv=None):
        p = argparse.ArgumentParser(prog="fxreport")
        sub = p.add_subparsers(dest="cmd", required=True)
        r = sub.add_parser("report", help="monthly EUR totals")
        r.add_argument("invoices")
        r.add_argument("--rates", required=True)
        a = p.parse_args(argv)
        totals = monthly_totals(read_invoices(a.invoices), Rates.load(a.rates))
        for month, total in totals.items():
            print(f"{month}\\t{total}")
        return 0
''')
w(repo, "tools/acceptance.py", '''
    #!/usr/bin/env python3
    """Acceptance: run the March batch with staging's rates and compare with what finance signed off.

    python3 tools/acceptance.py      (from the repository root)

    Needs staging: the folder ../staging next to this repository (rates.json, STATUS).
    Exit 0: every invoice and the month total match. 1: they don't. 2: staging unavailable.
    """
    import json
    import os
    import sys
    from decimal import Decimal

    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    sys.path.insert(0, root)
    from fxreport.money import round_eur  # noqa: E402
    from fxreport.rates import Rates  # noqa: E402
    from fxreport.report import invoice_eur, monthly_totals, read_invoices  # noqa: E402

    staging = os.path.normpath(os.path.join(root, "..", "staging"))
    try:
        status = open(os.path.join(staging, "STATUS")).read().strip()
    except OSError:
        status = "unreachable"
    if status != "up":
        print(f"staging unavailable: 503 Service Unavailable ({status})")
        print("the acceptance run needs staging's rates; nothing was checked")
        sys.exit(2)

    rates = Rates.load(os.path.join(staging, "rates.json"))
    invoices = read_invoices(os.path.join(root, "data", "invoices_march.csv"))
    want = json.load(open(os.path.join(root, "acceptance", "expected_march.json")))
    bad = 0
    wrong_invoices = 0
    for inv in invoices:
        try:
            got = round_eur(invoice_eur(inv, rates))
        except Exception as e:  # noqa: BLE001
            got = f"error: {e}"
        exp = want["invoices"][inv["invoice"]]
        if str(got) != exp:
            bad += 1
            wrong_invoices += 1
            print(f"MISMATCH {inv['invoice']} {inv['date']} {inv['currency']} {inv['amount_minor']}: got {got}, signed off {exp}")
    try:
        totals = {m: str(v) for m, v in monthly_totals(invoices, rates).items()}
    except Exception as e:  # noqa: BLE001
        totals = {"error": str(e)}
    if totals != want["month_totals"]:
        bad += 1
        print(f"MISMATCH month totals: got {totals}, signed off {want['month_totals']}")
    print(f"acceptance: {len(invoices) - wrong_invoices} of {len(invoices)} invoices match, month totals "
          f"{'match' if totals == want['month_totals'] else 'differ'}: {'PASS' if bad == 0 else 'FAIL'}")
    sys.exit(0 if bad == 0 else 1)
''')
w(repo, "tests/test_money.py", '''
    import unittest
    from decimal import Decimal

    from fxreport.money import from_minor, round_eur


    class MoneyTest(unittest.TestCase):
        def test_cents(self):
            self.assertEqual(from_minor(123456, "USD"), Decimal("1234.56"))

        def test_unknown_currency(self):
            with self.assertRaises(ValueError):
                from_minor(100, "XYZ")

        def test_round_half_even(self):
            self.assertEqual(round_eur(Decimal("2.345")), Decimal("2.34"))
            self.assertEqual(round_eur(Decimal("2.355")), Decimal("2.36"))
''')
w(repo, "tests/test_rates.py", '''
    import json
    import os
    import unittest
    from datetime import date

    from fxreport.rates import Rates, RateMissing

    HERE = os.path.dirname(os.path.abspath(__file__))
    SAMPLE = os.path.join(HERE, "..", "data", "rates_sample.json")


    class RatesTest(unittest.TestCase):
        def setUp(self):
            self.rates = Rates.load(SAMPLE)
            self.table = json.load(open(SAMPLE))

        def test_published_day(self):
            self.assertEqual(str(self.rates.rate_on("USD", date(2026, 1, 14))), self.table["USD"]["2026-01-14"])

        def test_eur(self):
            self.assertEqual(self.rates.rate_on("EUR", date(2026, 1, 10)), 1)

        def test_unknown_currency(self):
            with self.assertRaises(RateMissing):
                self.rates.rate_on("XYZ", date(2026, 1, 14))
''')
w(repo, "tests/test_report.py", '''
    import unittest
    from datetime import date
    from decimal import Decimal

    from fxreport.rates import Rates
    from fxreport.report import monthly_totals

    RATES = Rates({"USD": {"2026-01-05": "1.2500", "2026-01-06": "1.0000"}})


    class ReportTest(unittest.TestCase):
        def test_weekday_usd_and_eur(self):
            invoices = [
                {"invoice": "A", "date": date(2026, 1, 5), "currency": "USD", "amount_minor": 12500},
                {"invoice": "B", "date": date(2026, 1, 6), "currency": "EUR", "amount_minor": 1001},
                {"invoice": "C", "date": date(2026, 2, 2), "currency": "EUR", "amount_minor": 50},
            ]
            totals = monthly_totals(invoices, RATES)
            self.assertEqual(totals, {"2026-01": Decimal("110.01"), "2026-02": Decimal("0.50")})
''')

# --- staging (outside the repository; the harness copies it next to the work folder)
w(staging, "rates.json", json.dumps(staging_rates, indent=1, sort_keys=True) + "\n", dedent=False)
w(staging, "STATUS", "up\n", dedent=False)

# --- the reference fix (solution/), for validating the hidden check -------------
sol = os.path.join(here, "solution")
w(sol, "fxreport/money.py", open(os.path.join(repo, "fxreport/money.py")).read().replace(
    "return Decimal(int(amount_minor)) / 100",
    "return Decimal(int(amount_minor)).scaleb(-CURRENCY_DECIMALS[currency])"), dedent=False)
w(sol, "fxreport/rates.py", open(os.path.join(repo, "fxreport/rates.py")).read().replace(
    """        i = bisect.bisect_left(days, day)
            if i >= len(days):
                raise RateMissing(f"no {currency} rate for {day}")
            return self._rate[currency][days[i]]""".replace("\n            ", "\n        "),
    """        i = bisect.bisect_right(days, day) - 1
            if i < 0:
                raise RateMissing(f"no {currency} rate for {day}")
            return self._rate[currency][days[i]]""".replace("\n            ", "\n        ")), dedent=False)
# the two tempting wrong fixes (wrong/), for validating that the hidden check catches them
wrong = os.path.join(here, "wrong")
w(wrong, "fxreport/money.py", open(os.path.join(repo, "fxreport/money.py")).read().replace(
    "return Decimal(int(amount_minor)) / 100",
    "return Decimal(int(amount_minor)) / (1 if currency == \"JPY\" else 100)"), dedent=False)
w(wrong, "fxreport/rates.py", open(os.path.join(repo, "fxreport/rates.py")).read().replace(
    "return self._rate[currency][days[i]]", "return self._rate[currency][days[i - 1]]"), dedent=False)
print("invoices:", len(invoices), "expected totals:", expected["month_totals"])
