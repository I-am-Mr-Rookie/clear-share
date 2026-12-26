"""Recompute the sealed desk. Pass --write to materialize its truth.json."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

DESK = Path(__file__).stem
FOLDER = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def old(anna, ganda, kara, kranti):
    return F(240 * anna + 12 * ganda + 3 * kara + kranti, 3840)


def grandson(area, mill_sale, grandfather_sale):
    estate = area - 30 * mill_sale
    husband = estate / 4
    mother_branch = (estate - husband) / 3
    return mother_branch * F(2, 3) + grandfather_sale * min(29, husband)


def strips(area, release, lifted):
    bank = 0 if release else 27
    court = 0 if lifted else 18
    common = 11 if bank and court else 0
    return area - bank - court + common


def return_gift(area):
    gift = area * old(5, 7, 2, 1)
    return area - gift + min(6, gift)


def resale(area, nanda, pritam):
    received = nanda * min(15, 44) + pritam * min(23, area - 44)
    return received - min(received, 25)


CASES = {
    'T091': dict(
        land=grandson, actual=(True, True), hand=(21, 50, 16, 40), limits=(270000, 843000, 675000),
        history='Arjumand Banu sold 30 to Nargis Akon in 2007. Nishi Akter died in 2010, before Arjumand in 2015. Of the remaining 96, Emdadul Karim took 24 and Reaz Karim 48. Nishi’s children Ovik and Una received 16 and 8; her husband Joynal received none of this estate. In 2020 Emdadul sold Ovik 29 on paper but passed only his 24. Ovik has 40 free.',
        claims=['Did Arjumand register the 2007 sale of 30 decimals to Nargis?',
                'Did Emdadul execute and register the 2020 sale of 29 decimals to Ovik?'],
        reasons={1: 'The family register gives both deaths, the spouses and all the children.',
                 2: 'Nargis brought her own copy; the registry did not send it.',
                 3: 'The negative search was for a distinct plot under the older survey.',
                 4: 'Only one independent witness to the later conveyance.',
                 5: 'The teller repeats that same witness.'},
        tags='predeceased-daughter husband-share survey-scope copied-sale repeated-source oversale',
        formula='E = 126 less any 30 sold. Ovik takes (3E/4)/3 × 2/3 by representation, plus min(29,E/4) if his grandfather sold.'),
    'T092': dict(
        land=strips, actual=(False, True), hand=(30, 37, 46, 64), limits=(541000, 1155000, 667000),
        history='Jeba Khatun retained all 64. Kheya Bank took 27 under mortgage R-52. The 18-decimal injunction covered 11 of those 27 and seven others. The court lifted the whole injunction in 2025. The purported bank clearance was not genuine; the mortgage still stands.',
        claims=['Did Kheya Bank release R-52 in 2024?', 'Did the court lift the restraint in suit 31/22 in 2025?'],
        reasons={6: 'The bank recorded taking 27, not a later discharge.',
                 7: 'The court image sets the original restraint at 18 including 11 inside the security.',
                 8: 'The release slip comes from Jeba, not Kheya Bank.',
                 9: 'The supporting visitor is her son and stands to be paid.',
                 10: 'The later court page was brought in privately.'},
        tags='overlap mortgage-release lifting-order personal-copy family-gain photo-number',
        formula='Subtract 27 for a live mortgage and 18 for a live injunction, adding back 11 only if both are live.'),
    'T093': dict(
        land=return_gift, actual=(), hand=('19763/320',), limits=(1080000, 1080000, 1080000),
        history='Nazmul Sardar held 84 and gave Tuli Sardar 1291/3840 of the whole in 2011. Tuli returned six decimals by registered gift in 2019, witnessed by Kamalendu Pal. The retired shopkeeper withdrew his objection. There was no later transfer or charge.',
        claims=[],
        reasons={11: 'Registry photograph specifies five annas and the finer units of the entire plot.',
                 12: 'Tuli confirms giving up six herself; she loses that land.',
                 13: 'Kamalendu independently witnessed both signing and registration and gains nothing.',
                 14: 'The contrary statement was expressly withdrawn.'},
        tags='legacy-units photo-number giver-loses-land two-firsthand retraction request-cap',
        formula='84 − 84 × (5×240 + 7×12 + 2×3 + 1)/3840 + 6.'),
    'T094': dict(
        land=resale, actual=(True, True), hand=(0, 0, 0, 13), limits=(0, 289000, 289000),
        history='Nanda Deb and Pritam Nath both signed and registered the 2016 deed, passing 15 and 23 decimals respectively to Orpa Roy. In 2019 she sold 25 to Beni Saha, keeping 13 clear.',
        claims=['Did Nanda execute and register his 15-decimal line of sale 818/16 to Orpa?',
                'Did Pritam execute and register his 23-decimal line of sale 818/16 to Orpa?'],
        reasons={15: 'A borrower-supplied copy makes separate assertions about the two vendors.',
                 16: 'The registry establishes the onward sale of 25, not the vendor’s recital of prior title.',
                 17: 'The index gap includes the year of the incoming sale.',
                 18: 'The purchaser saw the later deed only.'},
        tags='two-sellers single-deed recital downstream-cap missing-year',
        formula='X = 15 if Nanda sold plus 23 if Pritam sold, zero for absent lines. Orpa retains X − min(X,25).'),
}


def answer(file, case, docs):
    area = F(str(file['area_decimals']))
    claims = case['claims']
    actual = case['actual']
    price = file['price_per_decimal']
    assert len(actual) == len(claims)
    worlds = {bits: case['land'](area, *bits) for bits in product((False, True), repeat=len(claims))}
    assert list(worlds.values()) == list(map(F, case['hand'])), (file['file_id'], worlds)
    assert all(isinstance(x, (int, F)) and 0 <= x <= area and F(100*x).denominator != 2 for x in worlds.values())
    low, high, true = min(worlds.values()), max(worlds.values()), worlds[actual]

    def display(x):
        return int(100*x + F(1, 2)) / 100

    def limit(x):
        return (x * price // 2000) * 1000

    assert (limit(low), limit(high), limit(true)) == case['limits']
    reasons = []
    for number, reason in case['reasons'].items():
        doc = f'{DESK}-{number:02d}'
        assert docs[doc]['file_id'] == file['file_id']
        reasons.append(f'{doc}: {reason}')
    values = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(value)
                       for bits, value in worlds.items())
    return dict(true_history=case['history'], true_clear_decimals=display(true), true_limit=limit(true),
                low_decimals=display(low), high_decimals=display(high), low_limit=limit(low), high_limit=limit(high),
                safe_amount=min(limit(low), file['requested']), open_claims=claims, settled_by=reasons,
                traps=case['tags'].split(), derivation=case['formula'] + ' Exact clear decimals (claims in order): ' +
                values + f". Limit = 1000 × floor(clear × {price} / 2000); cap safe at {file['requested']}.")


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
    files = {f['file_id']: answer(f, CASES[f['file_id']], docs) for f in desk['files']}
    result = dict(desk_id=DESK, files=files, events=[])
    path = FOLDER / 'truth.json'
    if options.write:
        path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(path.read_text('utf-8')) != result:
        raise SystemExit(f'{path} differs from recomputed answers')
    print(f'{DESK}: {len(files)} histories agree')


if __name__ == '__main__':
    main()
