"""Run with --write to materialize truth.json; without it, compare independently."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1] / 'desk_T3'


def calculate(desk):
    assert desk['desk_id'] == 'T3'
    loans = {f['file_id']: f for f in desk['files']}
    papers = {d['doc_id']: d for d in desk['documents']}
    results = {}

    def case(key, land, actual, areas, limits, history, claims, evidence, traps, derivation):
        f = loans[key]
        a = F(str(f['area_decimals']))
        worlds = {bits: land(a, *bits) for bits in product((False, True), repeat=len(claims))}
        exact = min(worlds.values()), max(worlds.values()), worlds[actual]
        assert all(type(x) in (int, F) and 0 <= x <= a for x in worlds.values())
        assert exact == tuple(map(F, areas)), (key, worlds)
        price = f['price_per_decimal']
        lo, hi, true = (1000 * (x * price // 2000) for x in exact)
        safe = min(lo, f['requested'])
        assert (lo, hi, true, safe) == limits, key
        low, high, real = (int(x * 100 + F(1, 2)) / 100 for x in exact)
        sources = []
        for n, text in evidence.items():
            doc = f'T3-{n:02}'
            assert papers[doc]['file_id'] == key
            sources.append(f'{doc}: {text}')
        work = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(area)
                         for bits, area in worlds.items())
        results[key] = dict(true_history=history, true_clear_decimals=real, true_limit=true,
                            low_decimals=low, high_decimals=high, low_limit=lo, high_limit=hi,
                            safe_amount=safe, open_claims=claims, settled_by=sources, traps=traps.split(),
                            derivation=derivation + ' Exact clear decimals (claims in order): ' + work +
                            f". Limit = 1000 × floor(clear × {price} / 2000); cap safe at {f['requested']}.")

    def strips(a):
        charged = 27 - 12
        barred = 6 + 5
        common = 6
        return a - (charged + barred - common)

    case('T031', strips, (), (43, 43, 43), (704000, 704000, 704000, 681500),
         'Rukhsana Mali kept all 63. Her loan covered 15 blue and 12 yellow decimals. The bank released yellow in 2022, retaining blue. In 2025 the court barred six blue and five yellow decimals, and nothing else.',
         [],
         {1: 'The bank took two separate coloured strips in 2017.',
          2: 'Its current security register releases all of yellow and keeps all of blue charged.',
          3: 'The court image restricts six within blue and five within yellow, not eight within yellow.'},
         'partial-release overlap court photo-number',
         'The court and the bank block the same six blue decimals. Deduct the union: 63 − (27 − 12) − (6 + 5) + 6.')

    def estate(a, reduced, charged):
        direct = a * F(3, 4) * F(2, 3)
        gift = F(12)
        restraint = F(8 if reduced else 0)
        mortgage = F(12 if charged else 0)
        return direct - restraint + gift - mortgage

    case('T032', estate, (True, True), (30, 50, 30), (572000, 953000, 572000, 572000),
         'Maliha Karim died holding 76. Her husband Atiq Haque received 19, her son Rameez Haque 38 and her daughter Amrita Haque 19. Atiq gave Rameez 12 by registered gift. The 2021 order initially blocked all 38 inherited by Rameez. In 2022 he mortgaged his separate gift and never redeemed it. In 2024 the court reduced its restraint to eight inherited decimals.',
         ['Did the court reduce its restraint on Rameez’s inherited share to eight decimals in 2024?',
          'Did Rameez mortgage the twelve decimals from Atiq to Atreyee Bank in 2022?'],
         {5: 'The death and complete family entry establish all three heirs.',
          6: 'Registered gift of twelve from the husband’s own inheritance.',
          7: 'The original order is limited to the son’s direct inheritance. The court supplied no subsequent orders.',
          8: 'Rameez supplied this purported variation himself.',
          9: 'The mortgage extract came through Amrita, not the lender.'},
         'husband gift court-variation disjoint-charges personal-copy multi-claim',
         'Rameez inherited 76 × 3/4 × 2/3 = 38 and received 12 from Atiq’s 19. The order blocks 38 or 8 of the former. The possible charge blocks 12 of the latter only.')

    def ledger(a, second):
        retained = a * F(5 * 20 + 10, 16 * 20) - 5
        charge = retained - F(15, 2) - (9 if second else 0)
        return retained - charge

    case('T033', ledger, (False,), ('15/2', '33/2', '15/2'), (174000, 383000, 174000, 174000),
         'Hazira Pervin owned 5 annas 10 gandas of 88, the rest belonging to Bakul Mia. She sold him five decimals and pledged her entire remaining 25.25. The lender discharged 7.50 in 2021. The 2024 paper was a proposal, not a further discharge; 17.75 remain charged.',
         ['Did Shaluk Bank release a further nine decimals of Hazira’s mortgage in 2024?'],
         {10: 'Registered transfer of five to Bakul before the security was taken.',
          11: 'The mortgage covers all of Hazira’s then remaining interest.',
          12: 'The lender released 7.50, but the supplied ledger stops in 2021.',
          13: 'One disinterested witness says he saw the second discharge.',
          14: 'The other witness expects payment from the loan and cannot supply independent confirmation.'},
         'legacy-units partial-release interested-witness ledger-cutoff',
         'Hazira’s 88 × 110/320 − 5 = 25.25 were all charged. Of these 7.50 were released, plus nine only if the second release occurred.')

    def priority(a, prior):
        available = a - (56 if prior else 0)
        return min(32, available) - 4

    case('T034', priority, (True,), (11, 28, 11), (234000, 597000, 234000, 234000),
         'Mitali Dey owned 71. In 2012 she registered a sale of 56 to Tahira Nasim. She attempted a registered sale of 32 to Shishir Das in 2013, but could pass only her last 15. A 2025 order restrains four of Shishir’s decimals.',
         ['Did Mitali sell 56 decimals to Tahira by registered deed 615/2012?'],
         {15: 'The earlier deed is only Tahira’s own copy.',
          16: 'An unrelated attestor saw execution and registration of the later sale.',
          17: 'Aruna saw the same execution and registration but says she is Tahira’s sister and benefits if Tahira’s purchase is upheld.',
          18: 'The negative registry search ends in 2011, before the alleged sale.',
          19: 'The court blocks exactly four decimals out of Shishir’s interest.'},
         'prior-sale oversale independent-witnesses search-window court',
         'The registered 2013 conveyance passed min(32, 71 − earlier sale). Subtract the four restrained decimals from the share that actually passed.')

    assert results.keys() == loans.keys()
    return dict(desk_id=desk['desk_id'], files=results, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    result = calculate(json.loads((ROOT / 'desk.json').read_text(encoding='utf-8')))
    path = ROOT / 'truth.json'
    if args.write:
        path.write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    if result != json.loads(path.read_text(encoding='utf-8')):
        raise SystemExit('T3: truth.json differs from the oracle')
    print('T3: 4 histories agree')
