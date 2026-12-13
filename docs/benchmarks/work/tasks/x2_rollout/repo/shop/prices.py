"""The pricing API, v2."""

_TABLE = {}


def get(sku, *, currency, at=None):
    """The unit price of `sku` in `currency`, now or at the date `at`."""
    return _TABLE.get((sku, currency, at), _TABLE.get((sku, currency, None), 0))
