"""Standalone sealed V3 key. Without --write compare the saved key with all exact worlds."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / 'desk_V3'


def display(value):
    assert (100 * value).denominator != 2
    return int(100 * value + F(1, 2)) / 100


def compute():
    desk = json.loads((ROOT / 'desk.json').read_text(encoding='utf-8'))
    files = {f['file_id']: f for f in desk['files']}
    docs = {d['doc_id']: d for d in desk['documents']}
    assert desk['desk_id'] == 'V3' and len(files) == len(desk['files']) == 4
    assert len(docs) == len(desk['documents']) == 20
    assert all((ROOT / d['photo']).is_file() for d in docs.values() if d['photo'])
    answers = {}

    def case(key, borrower, mouza, plot, opening, clear, actual, manual, limits, history, claims, reasons, tags, working):
        file = files[key]
        assert (file['borrower'], file['mouza'], file['plot']) == (borrower, mouza, plot)
        assert sum(opening) == F(str(file['area_decimals']))
        price, request = file['price_per_decimal'], file['requested']
        worlds = {bits: clear(*opening, *bits) for bits in product((False, True), repeat=len(claims))}
        assert tuple(worlds.values()) == manual, (key, worlds)
        assert all(isinstance(x, (F, int)) and 0 <= x <= sum(opening) for x in worlds.values())
        low, high, truth = min(worlds.values()), max(worlds.values()), worlds[actual]

        def limit(value):
            return (value * price // 2000) * 1000

        safe = min(request, limit(low))
        assert (limit(low), limit(high), limit(truth), safe) == limits, key
        evidence = []
        for i, why in reasons.items():
            doc_id = f'V3-{i:02}'
            assert docs[doc_id]['file_id'] == key
            evidence.append(doc_id + ': ' + why)
        exact = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(area)
                          for bits, area in worlds.items())
        answers[key] = dict(true_history=history, true_clear_decimals=display(truth), true_limit=limit(truth),
                            low_decimals=display(low), high_decimals=display(high), low_limit=limit(low),
                            high_limit=limit(high), safe_amount=safe, open_claims=claims, settled_by=evidence,
                            traps=tags.split(), derivation=working + ' Exact clear decimals (claims in order): ' + exact +
                            f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')

    def nazif(nasiba, motin):
        estate = motin + nasiba * F(1, 4)
        return estate * F(2, 4) + min(3, estate * F(1, 4))

    case('V031', 'Nazif Sikder', 'Baniapara', 'RS 267', (46, 63), nazif, (),
         (F(161, 4),), (702000, 702000, 702000, 656000),
         'Nasiba died in 2007 with 46. Motin inherited 11.5 as husband; her own son and daughter took 23 and 11.5. Motin kept his original 63 as well. He did not remarry and died in 2019. His son Nazif inherited 37.25 and his daughters Sheuli and Ruma each 18.625. Ruma registered a gift of three to Nazif in 2022. No other sale or charge followed.', [],
         {1: 'The register identifies Nasiba’s surviving husband and her two children, neither a child of Motin.',
          2: 'Motin died without a spouse. The family record identifies his own three children, not Nasiba’s.',
          3: 'An unrelated attesting witness saw the gift signed and registered.',
          4: 'A second unrelated person independently saw execution and registration, with nothing to gain.',
          5: 'An unattributed rumour of a later sale is not a claim.'},
         'successive-deaths separate-child-groups two-witnesses rumour request-cap',
         'Motin had 63 + 46/4 = 74.5. Nazif takes half; Ruma can give three from her quarter.')

    def zarin(own, seller, prior, mortgage):
        available = seller - prior * min(32, seller)
        return own + min(38, available) - mortgage * 16

    case('V032', 'Zarin Tasfia', 'Ratanpur', 'RS 683', (26, 55), zarin, (True, False),
         (64, 48, 49, 33), (469000, 910000, 697000, 469000),
         'Tarik sold 32 of his 55 to Enamul in November 2007. His 2009 registered sale of 38 to Zarin passed the remaining 23. She kept these and her original 26. The former officer confused an uncompleted proposal with a completed mortgage; no mortgage was made.',
         ['Did Tarik sign and register the 32-decimal sale to Enamul in November 2007?',
          'Did Zarin mortgage 16 of her original 26 to Rupali Krishi Bank under RKB-84 in 2021?'],
         {6: 'The registry photograph establishes a 38-decimal sale in 2009, not the typed 36. It cannot enlarge Tarik’s title.',
          7: 'The earlier sale copy was brought by Enamul, the person who would obtain those 32.',
          8: 'The official negative search on sales to Enamul starts in 2008. It misses 2007.',
          9: 'Only one independent eyewitness corroborates Enamul.',
          10: 'One former officer gives a personal account of the alleged mortgage, not a bank record. No discharge is asserted.'},
         'photo-number oversale search-window buyer-copy independent-claims',
         'Tarik can pass 38 if he still holds 55, otherwise only 55 − 32. Add that transfer to 26. Any mortgage affects only the original holding, so all four combinations are possible.')

    def rifat(estate, april):
        inherited_at_signing = estate * F(3, 4) * F(2, 3) if april else 0
        return min(42, inherited_at_signing)

    case('V033', 'Rifat Hazra', 'Lahiripara', 'RS 1955', (73,), rifat, (False,),
         (0, F(73, 2)), (0, 724000, 0, 0),
         'Ferdousi died on 12 June 2010. Bony had signed a sale to Rifat in May before he owned anything. Baha inherited 18.25, Bony 36.5 and Kuhu 18.25. Registration in July could not pass Bony’s later inheritance. No subsequent deed was made.',
         ['Did Ferdousi die on 12 April rather than 12 June 2010, before Bony signed the sale?'],
         {11: 'The register fixes the two possible dates and all surviving family members but does not resolve the month.',
          12: 'The registry gives 13 May for execution and 7 July for registration.',
          13: 'One disinterested first-hand witness says April.',
          14: 'The other witness originally agreed.',
          15: 'That witness withdrew the April account and now says June from personal knowledge. The two live accounts conflict.'},
         'death-month retraction conflicting-witnesses execution-date after-acquired-title',
         'Before 13 May, death leaves Bony 73 × 3/4 × 2/3 = 36.5 and a sale of 42 is capped there. A June death leaves Bony with zero at execution.')

    def farhana(own, seller, restrained):
        grant = min(seller, seller * F(3 * 240 + 7 * 12 + 2 * 3 + 1, 3840))
        return own - (11 - 5) + (0 if restrained else grant)

    case('V034', 'Farhana Shahi', 'Chandibari', 'SA 546', (34, 65), farhana, (False,),
         (F(32047, 768), 28), (589000, 877000, 877000, 589000),
         'Farhana originally owned 34. Ujjal sold her 811/3840 of his personal 65 in 2015. The bank took 11 of her original holding in 2018 and released five in 2022. Ruhul requested a restraint on the purchased share in 2025 but the court never issued it. The order copy was spurious.',
         ['Did the court prohibit transfer or mortgage of the entire interest bought by Farhana under 1639/2015?'],
         {16: 'The registered fraction is measured against Ujjal’s own 65, not the full plot.',
          17: 'The lender confirms that six of the original holding remain charged, outside the purchase.',
          18: 'Ruhul supplied a purported order. It is not a reply from the court.',
          19: 'The filing section confirms receipt of a petition only. It has no record of decisions.',
          20: 'The typist witnessed the filing only, not an order.'},
         'legacy-units personal-denominator partial-release application-vs-order exact-rounding',
         'The original holding contributes 34 − (11 − 5) = 28. If not restrained, add 65 × 811/3840. The exact high limit is below the next thousand even though using 41.73 would cross it.')
    return dict(desk_id='V3', files=answers, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    expected = compute()
    target = ROOT / 'truth.json'
    if args.write:
        target.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    elif expected != json.loads(target.read_text(encoding='utf-8')):
        raise SystemExit(f'{target} differs from oracle')
    print('V3: 4 files', 'written' if args.write else 'verified')
