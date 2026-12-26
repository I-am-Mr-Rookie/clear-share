"""Recompute the hand-read answers; --write saves them before comparison."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

DESK = Path(__file__).stem
FOLDER = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def ayesha(area, son, release):
    children = area * F(7, 8)
    return children / (3 + 2 * son) - (0 if release else 12)


def basir(area, karim, jalal):
    initial = 20
    added = min(18, 13) * karim + min(12, area - initial - 13) * jalal
    return initial + added - 8


def momtaz(area):
    gift = F(3 * 240 + 2 * 12 + 1 * 3 + 2, 3840)
    return area * (1 - gift) - 16


def rokon(area, part_release, lifted):
    return area - (21 - 9 * part_release) - (0 if lifted else 17)


CASES = {
    'U091': dict(
        land=ayesha, actual=(True, False), hand=('89/6', '161/6', '41/10', '161/10'), limits=(66000, 437000, 66000),
        history='Harun died holding all 92. His widow Salma, living son Rafi, daughter Ayesha and the two sons of his predeceased son Nabil survived. Salma took 1/8, and the children’s branches took 2:1:2 of the residue. Ayesha mortgaged 12 of her share in 2021; the alleged discharge never occurred.',
        claims=['Was Nabil Rahman, who died leaving two sons, also a son of Harun?', 'Did Padma Bank release Q-44 in March 2023?'],
        reasons={1: 'The family register confirms the death, spouse and two children. The damaged year is expressly outside its scope.',
                 2: 'Milon is the only remaining disinterested firsthand account of paternity.',
                 3: 'Rina withdrew her identification of the father.',
                 4: 'The registry records the mortgage in 2021 on Ayesha’s own inherited interest.',
                 5: 'Ayesha herself supplied the release copy.',
                 16: 'The separate family folio settles Nabil’s earlier death and children but omits his parents.'},
        tags='representation missing-page retraction mortgage-release post-inheritance',
        formula='Ayesha takes (92 × 7/8)/(3 + 2 if Nabil is a son, otherwise 3). Subtract 12 unless Q-44 was released.'),
    'U092': dict(
        land=basir, actual=(False, True), hand=(12, 24, 25, 37), limits=(250000, 773000, 501000),
        history='Basir Uddin owned 20, Karim Ali 13 and Jalal Ali 37. Jalal registered a sale of 12 to Basir in 2018. Karim’s supposed schedule was added to a copy; he never executed it. In 2020 Basir registered a gift of eight to Shapla Miah. He has 24 clear.',
        claims=['Did Karim execute and register his purported 18-decimal sale under deed 811/2018?', 'Did Jalal execute and register his 12-decimal sale under the same number?'],
        reasons={6: 'The image of the buyer’s private copy asserts both sales separately, not a single joint area.',
                 7: 'Sajjad saw neither execution nor registration; he read only the same copy.',
                 8: 'The registry excluded 2018 from its search.',
                 17: 'A later registered gift of eight is established, but the recitals about title are not certified.'},
        tags='separate-vendors photo-number oversale missing-year recital later-gift',
        formula='20 + min(18,13) if Karim sold + min(12,37) if Jalal sold, less the unconditional eight given away.'),
    'U093': dict(
        land=momtaz, actual=(), hand=('21713/768',), limits=(408000, 408000, 408000),
        history='Momtaz Yasmin gave 749/3840 of the 55-decimal plot to Popy Akter in 2020. In 2024 a court restrained 16 decimals of Momtaz’s remaining land. The order continues. No further conveyance occurred.',
        claims=[],
        reasons={9: 'The court restrained only 16 of Momtaz’s retained land, outside the gift.',
                 10: 'The current court return confirms the same restraint without amendment.',
                 18: 'Direct registered gift, fraction of the whole plot in four traditional units.'},
        tags='legacy-units partial-restraint request-cap',
        formula='55 × (1 − (3×240 + 2×12 + 1×3 + 2)/3840) − 16.'),
    'U094': dict(
        land=rokon, actual=(False, True), hand=(58, 75, 67, 84), limits=(881000, 1276000, 1140000),
        history='Rokon Mia retained all 96. He mortgaged the western 21 in 2018. The bank never released any of it. A court restrained a separate eastern 17 in 2021 and lifted that order in November 2025.',
        claims=['Did Padma Bank discharge nine decimals of L-18 in 2024?', 'Was the eastern restraint in case 44/21 lifted in November 2025?'],
        reasons={11: 'The registry establishes the original western mortgage of 21.',
                 12: 'The court identifies the eastern 17 as disjoint from the bank land.',
                 13: 'Hasina supplied a private discharge copy; she is also owed money.',
                 14: 'Mofazzel personally attended the hearing but is only one neutral witness.',
                 15: 'Rokon relies on those same two sources, not independent observations.'},
        tags='partial-release injunction family-gain disjoint',
        formula='96 − (21 less nine if partially discharged) − 17 unless the injunction was lifted.'),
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
