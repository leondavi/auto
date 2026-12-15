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
        print(f"{month}\t{total}")
    return 0
