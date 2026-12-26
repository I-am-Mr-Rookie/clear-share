"""Standalone exact-fraction answer key. Use --write only to materialize truth.json."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path

DESK = Path(__file__).stem
ROOT = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def display(area):
    assert (area * 100).denominator != 2
    return int(area * 100 + F(1, 2)) / 100


def compute():
    desk = json.loads((ROOT / 'desk.json').read_text(encoding='utf-8'))
    files = {f['file_id']: f for f in desk['files']}
    docs = {d['doc_id']: d for d in desk['documents']}
    assert desk['desk_id'] == DESK and len(files) == len(desk['files']) == 4
    assert 14 <= len(docs) == len(desk['documents']) <= 19
    assert all((ROOT / d['photo']).is_file() for d in docs.values() if d['photo'])
    results = {}

    def case(key, clear, real, by_hand, history, questions, reasons, tags, working):
        file = files[key]
        area = F(str(file['area_decimals']))
        price, request = file['price_per_decimal'], file['requested']
        worlds = {bits: clear(area, *bits) for bits in product((False, True), repeat=len(questions))}
        assert all(isinstance(x, (int, F)) and 0 <= x <= area for x in worlds.values())
        low, high, truth = min(worlds.values()), max(worlds.values()), worlds[real]

        def limit(x):
            return (x * price // 2000) * 1000

        safe = min(limit(low), request)
        assert (low, high, truth, limit(low), limit(high), limit(truth), safe) == by_hand, key
        evidence = []
        for i, why in reasons.items():
            doc = f'{DESK}-{i:02}'
            assert docs[doc]['file_id'] == key
            evidence.append(doc + ': ' + why)
        exact = '; '.join((''.join('Y' if z else 'N' for z in b) or 'fixed') + '=' + str(x)
                          for b, x in worlds.items())
        results[key] = dict(true_history=history, true_clear_decimals=display(truth), true_limit=limit(truth),
                            low_decimals=display(low), high_decimals=display(high), low_limit=limit(low),
                            high_limit=limit(high), safe_amount=safe, open_claims=questions, settled_by=evidence,
                            traps=tags.split(), derivation=working + ' Exact clear decimals (claims in order): ' + exact +
                            f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')

    def old_share(a):
        purchase = min(a, 24)
        fraction = F(2 * 240 + 8 * 12 + 2 * 3 + 1, 3840)
        return purchase + min(a - purchase, fraction * a)

    case('U061', old_share, (), (F(13297, 384),) * 3 + (562000, 562000, 562000, 500000),
         'Harun sold Morshed the southern 24 in 2004. In 2012 he gave Morshed another 583/3840 of the entire plot out of his remaining 46. The gift and purchase were registered. Neither is encumbered.', [],
         {1: 'The registry establishes the first 24.', 2: 'The later registered gift expressly measures the fraction against the entire 70.',
          3: 'The survey schedule locates the original purchase.', 4: 'Payment of tax for the whole does not convey the residual land.'},
         'legacy-units whole-plot tax', '24 + 70 × (2×240 + 8×12 + 2×3 + 1)/3840, which the donor can supply.')
    case('U062', lambda a, varied: a - 9 - 15 + 6 * varied, (False,),
         (31, 37, 31, 466000, 556000, 466000, 466000),
         'Mala kept title to all 55. The southern 15 were restrained in April 2024 and the northern nine remain mortgaged. Her copy of a purported November 2025 variation was an unsigned draft with a false certification; no variation occurred.',
         ['Did the court lift its restraint on six of the southern 15 on 9 November 2025?'],
         {5: 'The court issued the original order.', 6: 'The status reply stops before November 2025.',
          7: 'The bank confirms the live northern security, outside the order.', 8: 'The only purported variation comes via Mala, not the court.'},
         'court time-scope partial-variation borrower-copy disjoint-mortgage', 'Remove the northern nine in all worlds. Deduct 15 in the south, reduced to nine only by the disputed variation.')
    case('U063', lambda a, gift, release: 8 * gift + (a - 8 * gift) / 4 - 6 * (not release), (True, False),
         (11, 23, 17, 191000, 400000, 295000, 191000),
         'Sumita gave her husband Kamal eight by registered gift in 2016 and died holding 60 in 2018. Kamal inherited 15 and their son and daughter took the other 45 in ratio 2:1. Kamal charged six of his inherited share to Sonali Finance. The release print was wrong and the charge persists.',
         ['Did Sumita register the eight-decimal gift to Kamal before her death?', 'Did Sonali Finance release all six decimals securing KR-77 in 2023?'],
         {9: 'Death, marriage and children established by family and death registers.', 10: 'The gift copy is supplied by the recipient.',
          11: 'Registry confirms a mortgage confined to Kamal’s inherited share, not a release.',
          12: 'The purported release was forwarded by Kamal.', 13: 'A single retired employee recalls it first-hand, without sending an office record.'},
         'husband pre-death-gift two-claims release forwarded-mail', 'Add any gift to one quarter of what remained at death. The inherited share alone covers the six charged in either case. Deduct six unless released.')
    case('U064', lambda a, gift: 9 - min(9, 11) + min(22, 31 - 17) + min(14, a - 40) * gift, (True,),
         (14, 28, 28, 260000, 520000, 520000, 260000),
         'Dulu held 31 and gave 17 to Irin. Rashed sold 11 to Laila when he had only nine, so she got nine. Dulu then sold 22 to Rashed, passing his remaining 14 despite registering before the gift. Nargis later gave Rashed another 14 by a registered gift. He kept both acquisitions free.',
         ['Did Nargis register her 14-decimal gift to Rashed on 18 September 2019?'],
         {14: 'Dulu’s earlier signature commits 17 even though it was registered later.',
          15: 'Rashed signed away his initial nine before either incoming transfer.',
          16: 'Dulu’s later sale is capped at 14 despite the recital.',
          17: 'The gift copy comes from Rashed.', 18: 'The negative search ends in June, before the claimed registration.',
          19: 'A single independent witness saw the September gift.'},
         'execution-order oversale no-after-acquired-title recital partial-index', '9 − min(9,11) + min(22,31 − 17) + 14 if the September gift happened. No later acquisition cures the oversale.')
    return dict(desk_id=DESK, files=results, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    answer = compute()
    path = ROOT / 'truth.json'
    if args.write:
        path.write_text(json.dumps(answer, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    elif answer != json.loads(path.read_text(encoding='utf-8')):
        raise SystemExit(f'{path} differs from the oracle')
    print(DESK, '4 files', 'written' if args.write else 'verified')
