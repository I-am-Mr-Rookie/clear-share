"""python -B T1.py [--write] — check the sealed answers, or first generate them."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path


def case(land, actual, bounds, history, claims, settled, tags, working):
    return dict(land=land, actual=tuple(actual), bounds=bounds, true_history=history,
                open_claims=claims, settled_by=settled, traps=tags.split(), derivation=working)


def run(program, cases):
    parser = argparse.ArgumentParser()
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    if not __debug__:
        raise RuntimeError('Checks require assertions; run without -O.')
    program = Path(program).resolve()
    desk_id = program.stem
    folder = program.parent.parent / ('desk_' + desk_id)
    desk = json.loads((folder / 'desk.json').read_text('utf-8'))
    assert desk['desk_id'] == desk_id and len(desk['files']) == 4
    documents = {d['doc_id']: d for d in desk['documents']}
    assert len(documents) == len(desk['documents'])
    answers = {}
    for file, c in zip(desk['files'], cases, strict=True):
        key = file['file_id']
        area, price, request = F(str(file['area_decimals'])), file['price_per_decimal'], file['requested']
        assert len(c['open_claims']) == len(c['actual'])
        worlds = {bits: c['land'](area, *bits) for bits in product((False, True), repeat=len(c['actual']))}
        assert all(type(x) in (F, int) and 0 <= x <= area and F(x * 100).denominator != 2 for x in worlds.values()), key
        low, high, actual = min(worlds.values()), max(worlds.values()), worlds[c['actual']]
        assert (low, high, actual) == tuple(map(F, c['bounds'])), key

        def display(x):
            return int(x * 100 + F(1, 2)) / 100

        def limit(x):
            return (x * price // 2000) * 1000

        reasons = []
        for num, reason in c['settled_by'].items():
            doc_id = f'{desk_id}-{num:02}'
            assert documents[doc_id]['file_id'] == key
            reasons.append(f'{doc_id}: {reason}')
        amounts = '; '.join((''.join('Y' if bit else 'N' for bit in bits) or 'fixed') + '=' + str(x)
                            for bits, x in worlds.items())
        answers[key] = dict(true_history=c['true_history'], true_clear_decimals=display(actual),
                            true_limit=limit(actual), low_decimals=display(low), high_decimals=display(high),
                            low_limit=limit(low), high_limit=limit(high), safe_amount=min(request, limit(low)),
                            open_claims=c['open_claims'], settled_by=reasons, traps=c['traps'],
                            derivation=c['derivation'] + ' Exact clear decimals (claims in order): ' + amounts +
                            f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')
    assert len(answers) == 4
    assert all(item['file_id'] in answers for item in desk['people'] + desk['documents'])
    assert all((folder / d['photo']).is_file() for d in desk['documents'] if d['photo'])
    expected = dict(desk_id=desk_id, files=answers, events=[])
    path = folder / 'truth.json'
    if args.write:
        path.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    assert json.loads(path.read_text('utf-8')) == expected
    print(desk_id, len(answers), 'verified histories')


def two_estates(a):
    mother = F(68)
    father = a - mother + mother / 4
    return mother * F(3, 4) / 3 + father / 5 - F(13, 2)


def grandchild(a, daughter_first, extra_son):
    branch = a * F(7, 8) / 3
    children = branch if daughter_first else branch * F(3, 4)
    return children * 2 / (3 + 2 * extra_son)


cases = [
    case(two_estates, (), ('227/10',) * 3,
         'Jebun Noor owned 68 and Mahfuz Noor 44. Jebun died in 2009. Her husband Mahfuz took 17, their son Faiyaz 34 and daughter Rukaiya 17. Mahfuz died unmarried in 2016 with 61. His older son Shahed and Faiyaz each took 122/5 and Rukaiya 61/5. Rukaiya sold 6.50 to Morsalin in 2020; nothing else affected her share.',
         [], {1: 'Jebun died first, leaving her husband; he had no surviving spouse at his death.',
              5: 'The older boy was a child of Mahfuz only; the two younger children belonged to both.',
              10: 'The original registered sale image gives 6.50, not the keyed 8.50.'},
         'successive-estates half-sibling separate-holdings photo-number request-cap',
         'Rukaiya gets 68 × 3/4 × 1/3 from Jebun and (44 + 68/4) × 1/5 from Mahfuz. Subtract 13/2 sold.'),
    case(grandchild, (False, False), ('819/80', '91/4', '273/16'),
         'Sharif Huda died on 12 August 2014 holding 117. Anwara took 117/8 as widow and Rasel and Sheuli divided the rest two to one. Sheuli died on 14 August. Her husband Tipu took a quarter of her 273/8, and Tuhin and Trina shared the rest two to one. Tarek was a neighbour’s child, not Sheuli’s. No later claim burdens Tuhin’s inheritance.',
         ['Did Sheuli Huda die before Sharif Huda?', 'Was Tarek Kabir another surviving son of Sheuli Huda?'],
         {2: 'Sharif’s wife and both child branches are known. The two deaths fell on different days but their order is missing.',
          6: 'Sheuli’s husband, son Tuhin and daughter Trina are established; births elsewhere were not searched.',
          8: 'One independent eyewitness places Sheuli first.', 13: 'Another independent eyewitness places Sharif first.',
          16: 'A single midwife identifies a further living son born outside the union.'},
         'death-order representation conflicting-witnesses additional-child multi-claim exact-rounding',
         'Sheuli’s branch B = 117 × 7/8 × 1/3. Her husband gets none of B if she predeceased Sharif; otherwise he gets B/4. Tuhin gets 2/3 of what goes to the children, or 2/5 with Tarek.'),
    case(lambda a, married: (a - 19) / 4 if married else F(0), (True,), (0, 14, 14),
         'Kokila Banu sold 19 of 75 to Shamol in 2012. She married Moinul Matin in 2017 and remained married to him until her death in 2024. He took a quarter of the remaining 56 and her son Tawfiq and daughter Rimi took 28 and 14. Moinul’s share is unencumbered.',
         ['Was Moinul Matin Kokila Banu’s surviving husband when she died?'],
         {3: 'Registered sale of 19 before death.', 7: 'Death and two living children recorded, no marital status supplied.',
          11: 'Marriage and status copy came from the applicant, not the registrar.',
          14: 'Only one disinterested first-hand account supports the marriage through death.',
          17: 'The other witness is the applicant’s brother and would gain through him.'},
         'husband-claim personal-copy interested-sibling zero-floor',
         'The estate is 75 − 19. Moinul gets one quarter if the marriage subsisted at death and nothing otherwise.'),
    case(lambda a, lifted: a - 28 + 11 - 21 - (0 if lifted else 15 - 8), (False,), (21, 28, 21),
         'Shahana Majid held 38 and Rokon Mallik 28. Rokon sold her 11 in 2015. Shahana mortgaged 21 in 2019 and that charge remains. A 2023 injunction covers 15 of her land including eight already mortgaged. The application to vacate was unsuccessful; the purported discharge order is not genuine.',
         ['Did the court vacate the restraint on Shahana Majid’s 15 decimals in July 2025?'],
         {4: 'Rokon sold 11 to Shahana.', 9: 'The bank confirms its live charge on 21.',
          12: 'The court’s original schedule identifies an overlap of eight. It gives no later status.',
          18: 'The alleged later order is only a copy brought by Shahana.'},
         'overlapping-restraints court-status personal-copy',
         'Shahana has 38 + 11. Always exclude 21; while the injunction stands exclude only another 15 − 8.')]


if __name__ == '__main__':
    run(__file__, cases)
