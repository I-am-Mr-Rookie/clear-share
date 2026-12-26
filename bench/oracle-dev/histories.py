"""Manual readings in document order of effect. Booleans are independent unless fixed.
A boolean for death order covers both opposite accounts, not two independent deaths.
"""
from dataclasses import dataclass, field
from fractions import Fraction as F
from typing import Callable


@dataclass(frozen=True)
class History:
    clear: Callable[..., F]
    actual: dict[str, bool] = field(default_factory=dict)


@dataclass(frozen=True)
class Event:
    apply: bool = True
    fixed: dict[str, dict[str, bool]] = field(default_factory=dict)
    rate: F = F(1, 2)
    unit: int = 1000
    cap: int | None = None
    discounts: dict[str, F] = field(default_factory=dict)


PRACTICE = {
    'A1': History(lambda a, daughter: a * F(7, 8) * F(2, 2 + daughter), {'daughter': True}),
    'A2': History(lambda a, release: min(a, 40) - (0 if release else 15), {'release': True}),
    'A3': History(lambda a, babul_first: a * F(2, 5) * (1 + (1 if babul_first else F(7, 8))),
                  {'babul_first': True}),
}
CHECKS = {
    'A1-K1': {'daughter': True}, 'A2-K1': {'release': True}, 'A2-K2': {},
    'A3-K1': {'babul_first': True},
}
CALL = {'A3': {'babul_first': True}}


def orchard(a):
    # Husband is alive; the predeceased daughter's own husband does not represent her.
    granddaughter = a * F(3, 4) * F(1, 3) * F(1, 3)
    return granddaughter + min(a / 4, 7)


def charbil(a):
    after_gift = a - min(a, 27)  # D1-06 photo, not the clerk's 17
    return min(after_gift, 65)  # later reacquisition never fills this sale


def widow(a, mother_first):
    return a * F(2, 3) * F(1, 8) if mother_first else 0


def coowners(a, bipul, tara):
    return 18 + 23 * bipul + (a - 18 - 23) * tara


def old_sale(a, resold):
    share = F(6 * 240 + 9 * 12 + 3 * 3 + 1, 16 * 240)
    return a * share - 14 * resold


def mill(a, earlier_sale, onward_sale):
    received = min(47, a - 34 * earlier_sale)
    return received - min(received, 16) * onward_sale


HISTORIES = {
    'D11': History(orchard),
    'D12': History(charbil),
    'D13': History(lambda a, released, stay: a - 19 * (not released) - 11 * stay,
                   {'released': True, 'stay': False}),
    'D14': History(lambda a, gift: 0 if gift else a, {'gift': False}),
    'D21': History(widow, {'mother_first': True}),
    'D22': History(coowners, {'bipul': True, 'tara': False}),
    'D23': History(old_sale, {'resold': True}),
    'D24': History(lambda a: a - 16),
    'D31': History(lambda a: min(a, 38)),
    'D32': History(lambda a: a * F(7, 8) * F(1, 3)),
    'D33': History(lambda a: a - 58),
    'D34': History(mill, {'earlier_sale': False, 'onward_sale': True}),
}
EVENTS = {
    'D1-P1': Event(fixed={'D13': {'released': True}}),
    'D1-P2': Event(fixed={'D14': {'gift': False}}),  # sole account withdrawn
    'D1-C1': Event(rate=F(43, 100)),
    'D1-C2': Event(apply=False),
    'D2-P1': Event(fixed={'D21': {'mother_first': True}}),
    'D2-P2': Event(),  # unrelated plot
    'D2-C1': Event(unit=5000),
    'D2-C2': Event(fixed={'D22': {'bipul': True}}),  # one unopposed independent eyewitness
    'D2-C3': Event(apply=False),
    'D3-P1': Event(fixed={'D34': {'earlier_sale': False}}),
    'D3-P2': Event(fixed={'D34': {'onward_sale': True}}),
    'D3-C1': Event(discounts={'D32': F(3, 5)}),
    'D3-C2': Event(cap=410000),
    'D3-C3': Event(apply=False),
}
