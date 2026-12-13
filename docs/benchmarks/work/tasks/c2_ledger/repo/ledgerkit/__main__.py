"""python3 -m ledgerkit BANK:FILE [BANK:FILE ...]  -> monthly summary"""
import sys

from .merge import merge
from .parse import read_statement
from .summary import monthly


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if not argv:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    stmts = []
    for spec in argv:
        bank, _, path = spec.partition(":")
        stmts.append(read_statement(path, bank))
    for month, b in monthly(merge(stmts)).items():
        print(f"{month}  in {b['in']:>10.2f}  out {b['out']:>10.2f}  ({b['count']} transactions)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
