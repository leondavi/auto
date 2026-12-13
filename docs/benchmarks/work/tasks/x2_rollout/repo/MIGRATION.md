
# Pricing API v2 migration

`shop.pricing.fetch_price` is replaced by `shop.prices.get`.

| Old | New |
|---|---|
| `from shop.pricing import fetch_price` | `from shop import prices` |
| `fetch_price(sku, currency)` | `prices.get(sku, currency=currency)` |
| `fetch_price(sku, currency, when)` | `prices.get(sku, currency=currency, at=when)` |
| `fetch_price(sku=s, currency=c)` | `prices.get(s, currency=c)` |

`prices.get` takes the SKU as its only positional argument; `currency` and `at` are keyword-only. Keep each argument's expression as it is.
