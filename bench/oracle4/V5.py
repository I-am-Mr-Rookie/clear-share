"""Compare the sealed hand readings with truth.json, or materialize them with --write."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

DESK = Path(__file__).stem
DIR = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def fabiha(area, father_gift, older_son):
    direct = 16 * father_gift
    father = area - 40 - direct
    mother = 40 + father / 8
    return direct + father * F(7, 8) / 3 + mother / (3 + 2 * older_son)


def rebati(area):
    units = 6 * 240 + 4 * 12 + 2 * 3 + 2
    return 21 + min(area - 21, area * F(units, 3840)) - 9


def meher(area, bank_release, court_lift):
    # A,B,C,D are the four distinct blocks, in order on the survey sheet.
    blocks = (9, 12, 7, area - 28)
    free_of_bank = {0, 1} if bank_release else set()
    restrained = set() if court_lift else {0, 2}
    return sum(blocks[i] for i in free_of_bank - restrained)


def riaj(area, prior_sale, gift):
    fatema = area - 11 - 35
    # Signing order differs from the order on the registration index.
    fatema -= prior_sale * min(27, fatema)
    fatema += gift * min(17, 35)
    return 11 + min(46, fatema)


CASES = {
    'V051': dict(
        land=fabiha, initial=(80, 40), actual=(True, True),
        hand=(40, '100/3', '152/3', '664/15'), limits=(595000, 904000, 790000),
        history='Muntasir Bashar held 80 and Tanzila Kader held 40. In 2007 Muntasir gave Fabiha 16 by registered deed. Upon his death in 2013 his widow received eight and Arman and Fabiha divided 56 in the ratio 2:1. Tanzila died widowed in 2020 holding 48. Her sons Dihan and Arman and daughter Fabiha divided that estate 2:2:1. Dihan was not a child of Muntasir. Fabiha retained all three acquisitions free of claims.',
        claims=['Did Muntasir register the 16-decimal gift to Fabiha in 2007?',
                'Was Dihan Kamal a son of Tanzila Kader from before her marriage to Muntasir?'],
        reasons={1: 'The direct register fixes Muntasir’s death, surviving wife and complete list of his children.',
                 2: 'The later register fixes Tanzila’s death as a widow, her two children by Muntasir and the gap in its earlier coverage.',
                 3: 'Fabiha herself delivered the gift copy; the deed would benefit her.',
                 4: 'Dihan claims through his mother and would receive land. His account alone cannot settle it.',
                 5: 'The negative gift search starts after the claimed registration year.'},
        tags='successive-estates maternal-half-brother pre-death-gift interested-claimant search-scope',
        formula='For a gift G of 0 or 16, the father leaves E = 80 − G. Fabiha takes G + 7E/24 + (40 + E/8)/k, where k is 5 with Dihan or 3 without him.'),
    'V052': dict(
        land=rebati, initial=(21, 52), actual=(), hand=('19411/480',), limits=(679000, 679000, 679000),
        history='Rebati Mondal held 21 and Koruna Ray held 52. Koruna made a registered gift to Rebati of 187/480 of the whole plot in 2014. In 2021 Rebati sold nine by registered deed to Hirak Mitra. The rest of her share remains clear.',
        claims=[],
        reasons={6: 'The registry image gives six annas plus three finer units and specifies the whole plot.',
                 7: 'First unrelated witness saw Rebati sign and the office complete registration.',
                 8: 'Second unrelated witness independently saw execution and registration of the same sale. Neither gains.',
                 9: 'The only opposing account was explicitly withdrawn, leaving no neutral firsthand contradiction.'},
        tags='legacy-units photo-number whole-plot two-firsthand retraction request-cap',
        formula='21 + min(52,73 × (6×240 + 4×12 + 2×3 + 2)/3840) − 9.'),
    'V053': dict(
        land=meher, initial=(48,), actual=(True, False), hand=(0, 0, 12, 21), limits=(0, 435000, 249000),
        history='Meher Nigar owns all 48. The 2021 mortgage covered every block. The bank released blocks A and B in 2022, leaving C and D charged. The 2023 order restrained A and C. The private copy purporting to lift it was inaccurate; the order remains in force. Only B is free.',
        claims=['Did Tista Bank release blocks A and B under security K-206 in 2022?',
                'Was the injunction over A and C in case 58/23 vacated in 2025?'],
        reasons={10: 'The official block sheet fixes the disjoint areas on this plot.',
                 11: 'The direct mortgage entry covers the whole plot, not just the roadside blocks.',
                 12: 'The alleged partial discharge was delivered by the borrower, not the bank.',
                 13: 'The court confirms the original restraint over A and C only.',
                 14: 'The later court copy came through a private individual. It is not a direct court return.'},
        tags='four-block-map overlapping-restraints conditional-value private-copy partial-release',
        formula='Without release no block is clear. With release the bank leaves A+B free, 9+12. While the order persists only B survives; the restraint on C does not cost another seven.'),
    'V054': dict(
        land=riaj, initial=(11, 40, 35), actual=(True, False), hand=(51, 57, 24, 41), limits=(358000, 850000, 358000),
        history='Riaj Haque began with 11, Fatema Latif with 40 and Shafqat Noor with 35. Fatema signed a registered sale of 27 to Ira Choudhury on 1 April 2011. The supposed 4 April gift by Shafqat never took place. On 10 April Fatema sold 46 on paper to Riaj but could pass only her remaining 13. Ira’s later registration did not reverse that priority. Riaj retained 24 unencumbered.',
        claims=['Did Fatema execute the 27-decimal sale to Ira on 1 April 2011 and register it in May?',
                'Did Shafqat execute the 17-decimal gift to Fatema on 4 April 2011 and register it in May?'],
        reasons={15: 'The registry establishes the 10 April sale to Riaj, not the assertion that Fatema had 46 to sell.',
                 16: 'Ira supplied the earlier sale copy and would acquire land under it.',
                 17: 'Shafqat alone claims firsthand knowledge of his own gift. His surrender of land makes him eligible but he is just one source.',
                 18: 'The official index reports April registrations only. It rules out neither alleged May registration.',
                 19: 'The market note repeats Shafqat. The additional talk of a mortgage is expressly unsourced hearsay.'},
        tags='signing-priority multiple-transfers oversale recital month-scope rumour',
        formula='At signing Fatema has X = 40 − (27 if sold earlier, else 0) + (17 if gifted, else 0). Riaj receives min(46,X) in addition to his original 11.'),
}


def figures(file, case, docs):
    area = F(str(file['area_decimals']))
    assert sum(case['initial']) == area
    price = file['price_per_decimal']
    claims = case['claims']
    worlds = {bits: case['land'](area, *bits) for bits in product((False, True), repeat=len(claims))}
    assert tuple(worlds.values()) == tuple(map(F, case['hand'])), (file['file_id'], worlds)
    assert all(isinstance(x, (int, F)) and 0 <= x <= area and F(100 * x).denominator != 2 for x in worlds.values())
    low, high = min(worlds.values()), max(worlds.values())
    true = worlds[case['actual']]

    def display(x):
        return int(100 * x + F(1, 2)) / 100

    def limit(x):
        return (x * price // 2000) * 1000

    assert (limit(low), limit(high), limit(true)) == case['limits'], file['file_id']
    reasons = []
    for number, reason in case['reasons'].items():
        doc = f'{DESK}-{number:02d}'
        assert docs[doc]['file_id'] == file['file_id']
        reasons.append(f'{doc}: {reason}')
    work = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(value)
                    for bits, value in worlds.items())
    return dict(true_history=case['history'], true_clear_decimals=display(true), true_limit=limit(true),
                low_decimals=display(low), high_decimals=display(high), low_limit=limit(low), high_limit=limit(high),
                safe_amount=min(limit(low), file['requested']), open_claims=claims, settled_by=reasons,
                traps=case['tags'].split(), derivation=case['formula'] + ' Exact clear decimals (claims in order): ' +
                work + f". Limit = 1000 × floor(clear × {price} / 2000); cap safe at {file['requested']}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    options = parser.parse_args()
    if not __debug__:
        raise RuntimeError('Do not disable assertions')
    desk = json.loads((DIR / 'desk.json').read_text('utf-8'))
    assert desk['desk_id'] == DESK
    docs = {d['doc_id']: d for d in desk['documents']}
    assert len(docs) == len(desk['documents'])
    for doc in docs.values():
        if doc['photo']:
            assert (DIR / doc['photo']).is_file()
    assert [f['file_id'] for f in desk['files']] == list(CASES)
    files = {f['file_id']: figures(f, CASES[f['file_id']], docs) for f in desk['files']}
    answers = dict(desk_id=DESK, files=files, events=[])
    path = DIR / 'truth.json'
    if options.write:
        path.write_text(json.dumps(answers, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(path.read_text('utf-8')) != answers:
        raise SystemExit(f'{path} differs from recomputed answers')
    print(f'{DESK}: {len(files)} histories agree')


if __name__ == '__main__':
    main()
