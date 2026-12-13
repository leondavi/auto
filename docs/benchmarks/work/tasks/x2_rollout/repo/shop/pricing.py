"""The old pricing API (deprecated). Use shop.prices."""
from shop import prices


def fetch_price(sku, currency, when=None):
    """Deprecated: prices.get(sku, currency=currency, at=when)."""
    return prices.get(sku, currency=currency, at=when)
