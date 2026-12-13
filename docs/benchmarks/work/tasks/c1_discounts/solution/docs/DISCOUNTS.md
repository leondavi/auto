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
