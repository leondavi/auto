"""python3 -m invoicer <invoice.json> [--format text|csv]"""
import argparse
import sys

from . import loader, render_csv, render_text


def main(argv=None):
    p = argparse.ArgumentParser(prog="invoicer")
    p.add_argument("file")
    p.add_argument("--format", choices=["text", "csv"], default="text")
    a = p.parse_args(argv)
    try:
        inv = loader.load(a.file)
    except (OSError, ValueError) as e:
        print(f"invoicer: {e}", file=sys.stderr)
        return 1
    sys.stdout.write(render_text.render(inv) if a.format == "text" else render_csv.render(inv))
    return 0


if __name__ == "__main__":
    sys.exit(main())
