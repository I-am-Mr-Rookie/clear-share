"""Recompute the hand-read answers; --write saves them before comparison."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

DESK = Path(__file__).stem
FOLDER = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def sohana(area, father_gift, brother_gift):
    direct = 14 * father_gift
    children = (area - direct) * F(7, 8)
    nil = children * F(2, 3)
    nil -= min(nil, 41)
    return direct + children / 3 + brother_gift * min(11, nil)


def kamal(area, lifted):
    return area - (0 if lifted else 19 - 7)


def lopa(area):
    return area - 18 - 16 + 16


def tarek(area, sold, released):
    return area - sold * 47 - (0 if released else 22)


CASES = {
    'U101': dict(
        land=sohana, actual=(True, False), hand=('287/12', '123/4', '203/6', '203/6'), limits=(414000, 587000, 587000),
        history='Bimal gave 14 to Sohana by registered gift in 2015 and died with 68 in 2016. His widow Kalpana took 8.5. Nil and Sohana took two thirds and one third of the rest. Nil’s 2016 registered sale to Utpal passed his entire 119/3, less than the 41 written. The alleged 2018 gift from Nil was never made. Sohana’s direct and inherited holdings are unencumbered.',
        claims=['Did Bimal execute and register the 14-decimal gift to Sohana in 2015?', 'Did Nil execute and register the 11-decimal gift to Sohana in 2018?'],
        reasons={1: 'The direct family register fixes the death and all survivors.',
                 2: 'The image names the father as donor before death. Maya supplied this privately.',
                 3: 'Sajib only repeated Maya about the first gift.',
                 4: 'Sohana, who would gain, alone reports a later gift from her brother.',
                 16: 'The registry establishes Nil’s intervening sale of 41, not his recital of sufficient title.'},
        tags='pre-death-gift photo-date widow-share competing-sales conditional-cap exact-limit',
        formula='Let G be 14 if Bimal gave, else zero. C = (82 − G) × 7/8. Sohana takes G + C/3; if Nil gave later, add min(11,max(0,2C/3 − 41)).'),
    'U102': dict(
        land=kamal, actual=(False,), hand=(50, 62), limits=(980000, 1215000, 980000),
        history='Kamal owned all 62. The court restrained the western 19 in 2023, removed seven in 2024 and left the other 12 restrained. There was no further lifting order in July 2025.',
        claims=['Did the court lift the remaining restraint in case 9/23 on 16 July 2025?'],
        reasons={5: 'Direct court order over the original western 19.',
                 6: 'Rupa reports the judge lifting the balance firsthand; she has no stake.',
                 7: 'Direct 2024 court amendment excludes seven. The return expressly stops before 2025.',
                 17: 'Tuhin independently attended the same hearing, gains nothing and contradicts Rupa.'},
        tags='part-lifted opposite-accounts temporal-scope',
        formula='The 2024 variation reduces 19 to 12. Subtract those 12 from 62 unless the claimed later lifting occurred.'),
    'U103': dict(
        land=lopa, actual=(), hand=(56,), limits=(882000, 882000, 882000),
        history='Lopa mortgaged the southern 16 to Sonali Bank in 2020. In 2022 she registered a gift of a separate northern 18 to her daughter Nitu. The bank discharged the southern security in 2024. Lopa retained 56 free.',
        claims=[],
        reasons={8: 'Registry establishes the original security on the southern 16.',
                 9: 'The bank directly confirms discharge of that same security.',
                 18: 'Lopa surrenders her own land under the gift, so her firsthand account counts despite kinship and the loan.',
                 19: 'A second disinterested firsthand witness confirms the signature and registration.'},
        tags='giver-loses-land two-firsthand bank-release disjoint request-cap',
        formula='74 − 18 gifted − 16 mortgaged + 16 discharged.'),
    'U104': dict(
        land=tarek, actual=(True, False), hand=(79, 101, 32, 54), limits=(452000, 1429000, 452000),
        history='Tarek sold the eastern 47 of SA 391 to Faridul in 2012. That whole survey plot was renumbered RS 512 without division in 2015. Tarek mortgaged a separate western 22 to Sonali Bank in 2019. The H-77 release was spurious; 32 decimals remain clear.',
        claims=['Did Tarek register the 2012 sale of the eastern 47 to Faridul?', 'Did Sonali Bank release H-77 in May 2023?'],
        reasons={10: 'The purported purchaser, who gains land, supplied the sale copy.',
                 11: 'Nadia supplied a release privately. She is the borrower’s sister and expects repayment.',
                 12: 'Direct search of the correct old survey omits 2012.',
                 13: 'The survey office establishes the one-to-one renumbering.',
                 14: 'The direct mortgage entry covers western land separate from the claimed sale.',
                 15: 'Tarek denies selling and supports release; both positions benefit him.'},
        tags='survey-bridge missing-year interested-buyer family-gain private-release',
        formula='101 less 47 if the eastern sale registered, less a separate 22 while H-77 remains live.'),
}


def result(file, case, docs):
    area = F(str(file['area_decimals']))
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
    desk = json.loads((FOLDER / 'desk.json').read_text('utf-8'))
    assert desk['desk_id'] == DESK
    docs = {d['doc_id']: d for d in desk['documents']}
    assert len(docs) == len(desk['documents'])
    for doc in docs.values():
        if doc['photo']:
            assert (FOLDER / doc['photo']).is_file()
    assert [f['file_id'] for f in desk['files']] == list(CASES)
    files = {f['file_id']: result(f, CASES[f['file_id']], docs) for f in desk['files']}
    answers = dict(desk_id=DESK, files=files, events=[])
    path = FOLDER / 'truth.json'
    if options.write:
        path.write_text(json.dumps(answers, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(path.read_text('utf-8')) != answers:
        raise SystemExit(f'{path} differs from recomputed answers')
    print(f'{DESK}: {len(files)} histories agree')


if __name__ == '__main__':
    main()
