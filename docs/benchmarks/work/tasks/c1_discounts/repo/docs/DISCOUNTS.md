# Discounts on line items (requested)

A line item may have an optional `"discount"`.

## Format

- A **percentage**: digits with at most two decimals, then `%`: `"10%"`, `"12.5%"`. It must be between 0 and 100 (inclusive).
- A **fixed amount**: digits with at most two decimals: `"5"`, `"2.50"`. A JSON number (`5`, `2.5`) is accepted as a fixed amount too.
- Anything else, such as `"10 %"`, `"abc"`, `"-5"` or `"5.555"`, is an error. So is a percentage over 100, and a fixed amount larger than the line's amount. The loader raises `ValueError`, and the message names the item the way other loader errors do (`"item 2: ..."`).

## Arithmetic

- A percentage applies to the line amount (quantity x unit price). The line's **discount** is that amount x percentage / 100, rounded half-up to cents.
- A fixed amount applies to the whole line, not to each unit. The line's discount is that amount.
- The line's **net** is its rounded amount (as today) minus its discount.
- The **subtotal** is the sum of the line nets. Tax is the subtotal x the tax rate, rounded half-up once, as today. Total = subtotal + tax.

Example: 1 x 10.25 with `"50%"`: the discount is 5.125, rounded to 5.13, so the net is 10.25 - 5.13 = 5.12.

## Text output

A line with a discount is followed by an indented line with the discount as a negative amount, in the amount column: `  discount 10%` for a percentage, `  discount` for a fixed amount. The item's own line still shows its amount before the discount. When any line has a discount, a `Discounts` line with the sum of the discounts (negative) comes before `Subtotal`, and `Subtotal` is the net.

An invoice without any discount renders exactly as it does today.

For [samples/inv-1002.json](../samples/inv-1002.json):

```
Invoice INV-1002
Customer: Northwind Traders

Consulting (hours) x3                     360.00
  discount 10%                            -36.00
Travel x1                                  86.40
Printed manuals x25                        83.33
  discount                                 -5.00
------------------------------------------------
Discounts                                 -41.00
Subtotal                                  488.73
Tax (20%)                                  97.75
Total EUR                                 586.48
```

## CSV output

Two new columns at the end, for every invoice: `discount` (the line's discount, positive, two decimals; empty when the line has none) and `net`.

```
description,quantity,unit_price,amount,discount,net
Consulting (hours),3,120.00,360.00,36.00,324.00
Travel,1,86.40,86.40,,86.40
Printed manuals,25,3.33,83.33,5.00,78.33
```

## Discount codes

An invoice may have a `"code"`, such as `"SPRING10"`. Codes are listed in `codes.json` at the top of the project:

```json
{"SPRING10": {"percent": "10", "expires": "2026-12-31"}}
```

- Codes match regardless of case: `"spring10"` is `SPRING10`.
- An invoice with a code must have a `"date"` (`YYYY-MM-DD`). A code that is not in `codes.json`, or that expired before the invoice's date, is an error: the loader raises `ValueError`. A code is still valid on its `expires` date.
- The code's percentage applies to the subtotal (the sum of the line nets), rounded half-up to cents. Tax is computed on the subtotal minus the code's discount; the total is the subtotal minus the code's discount plus tax. `totals.compute()` still returns `subtotal` (the sum of the line nets), `tax` and `total`.
- In the text output, a `Code <CODE>` line (the code in capitals) with the negative amount comes right after `Subtotal`.

For [samples/inv-1003.json](../samples/inv-1003.json) (inv-1002 with the code `spring10`):

```
Invoice INV-1003
Customer: Northwind Traders

Consulting (hours) x3                     360.00
  discount 10%                            -36.00
Travel x1                                  86.40
Printed manuals x25                        83.33
  discount                                 -5.00
------------------------------------------------
Discounts                                 -41.00
Subtotal                                  488.73
Code SPRING10                             -48.87
Tax (20%)                                  87.97
Total EUR                                 527.83
```

## Currencies without cents

For `JPY` and `KRW`, every amount is rounded half-up to a whole unit and written without decimals, in the text and the CSV output: unit prices, line amounts, discounts, the subtotal, tax and total. A percentage discount is computed on the unrounded line amount, as for other currencies, then rounded to a whole unit.

For [samples/inv-1004.json](../samples/inv-1004.json):

```
Invoice INV-1004
Customer: Kyoto Tea House

Tea set x2                                  2501
Cups x3                                     1000
  discount 10%                              -100
------------------------------------------------
Discounts                                   -100
Subtotal                                    3401
Tax (10%)                                    340
Total JPY                                   3741
```

```
description,quantity,unit_price,amount,discount,net
Tea set,2,1251,2501,,2501
Cups,3,333,1000,100,900
```
