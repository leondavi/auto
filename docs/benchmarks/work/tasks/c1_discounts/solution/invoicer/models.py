"""Invoice and line item."""
from dataclasses import dataclass, field
from decimal import Decimal
from typing import List, Optional


@dataclass
class LineItem:
    description: str
    quantity: Decimal
    unit_price: Decimal
    discount_pct: Optional[Decimal] = None
    discount_fixed: Optional[Decimal] = None

    @property
    def amount(self) -> Decimal:
        """quantity x unit price, unrounded."""
        return self.quantity * self.unit_price


@dataclass
class Invoice:
    number: str
    customer: str
    currency: str
    tax_rate: Decimal          # e.g. Decimal("0.20") for 20%
    items: List[LineItem] = field(default_factory=list)
    code: Optional[str] = None
    code_percent: Optional[Decimal] = None
