"""Parse statement dates: 'MM/DD/YYYY' or 'DD/MM/YYYY'."""
import datetime


def detect_order(samples):
    """Guess whether dates are month-first or day-first from the first one."""
    first = samples[0].split("/")
    if int(first[0]) > 12:
        return "DMY"
    return "MDY"


def parse_date(text, order):
    a, b, y = (int(x) for x in text.strip().split("/"))
    month, day = (a, b) if order == "MDY" else (b, a)
    try:
        return datetime.date(y, month, day)
    except ValueError:
        return None
