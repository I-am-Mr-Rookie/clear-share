"""python -B U1.py [--write] — check the sealed answers, or first generate them."""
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


def rafiq(a, son_first, another_daughter):
    jalal_branch = a * F(2, 3)
    children = jalal_branch if son_first else jalal_branch * F(7, 8)
    return children * 2 / (3 + another_daughter)


cases = [
    case(lambda a, son: a * F(7, 8) / (3 + 2 * son), (True,), ('161/10', '161/6', '161/10'),
         'Nirmal Sen held all 92 until his death in March 2012. His wife Kanika survived. Their sons Arun and Ratan and daughter Madhuri survived too. Ratan was born in a different district and does not appear in the local list. Kanika took one eighth and the children shared the residue 2:2:1. Madhuri retained her share free of charges.',
         ['Was Ratan Sen another living son of Nirmal Sen at his death?'],
         {1:'Death and surviving wife recorded directly.', 5:'The local register establishes Arun and Madhuri but does not cover outside births.',
          9:'One unrelated birth attendant identifies Ratan and knows he is alive.', 17:'The field card repeats that same person, not a new witness.'},
         'additional-son partial-register repeated-witness',
         'Madhuri takes one unit out of three or five from 92 × 7/8 after Kanika’s eighth.'),
    case(rafiq, (False, True), ('63/2', 48, '63/2'),
         'Amina Hossain held 108 when she died widowed on 4 May 2010. Her son Jalal took 72 and daughter Shirin 36. Jalal died on 9 September 2012 leaving wife Salma, son Rafiq and daughters Runa and Mita. Salma took nine; Rafiq took half the remaining 63. No later dealings affected the land.',
         ['Did Jalal Hossain die before Amina Hossain?', 'Was Mita Hossain a further surviving daughter of Jalal Hossain?'],
         {2:'Office records show both deaths and Amina’s children but not the order of death.',
          6:'Jalal’s surviving wife and two local children are recorded, not births elsewhere.',
          10:'Only the midwife claims a third child born elsewhere.', 11:'Only one independent eyewitness places Amina first.',
          18:'Salma says Amina went first too, but she obtains land through that account.'},
         'death-order substitution additional-daughter interested-widow',
         'Jalal’s line is 108 × 2/3. His wife takes 1/8 of that only if he outlived Amina. Rafiq takes 2/3 of the children’s part without Mita, 2/4 with her.'),
    case(lambda a: 18 + (a - 18) * F(3, 4) * F(2, 3), (), (41, 41, 41),
         'Parul Das sold 18 of her 64 to her son Sourav in 2012 and died in 2024. Her husband Haran Das survived and took a quarter of the remaining 46. Sourav and Tuli shared the rest two to one. Sourav kept his purchased and inherited interests unencumbered.', [],
         {3:'The registered pre-death sale was to the borrower himself.', 7:'Death and complete children list.',
          12:'The marriage registrar records Haran as surviving husband.', 15:'The crop arrangement did not convey land.'},
         'prior-purchase husband-share request-cap',
         'Keep the purchased 18 separate, then add (64 − 18) × 3/4 × 2/3 inherited.'),
    case(lambda a, lifted: a - 22 + 9 - (0 if lifted else 12), (True,), (32, 44, 44),
         'Lata owned 35 and Bimal 22. Bimal sold her nine in 2008, then charged ten of his remaining 13 in 2015. The 2024 restraint on 12 of Lata’s own holding was vacated on 17 July 2025. The copy is genuine. Her land is clear.',
         ['Did the court withdraw the restraint on Lata Roy’s 12 decimals on 17 July 2025?'],
         {4:'Registered sale of nine to Lata.', 8:'The mortgage concerns Bimal’s retained land only.',
          13:'The court establishes the original restraint but gives no later status.', 14:'The alleged withdrawal is an image brought by the applicant, not sent by the court.',
          16:'The bank search on Bimal cannot decide the court status on Lata’s land.'},
         'other-owner-security court-order personal-copy photo',
         '35 + 9, less 12 while the restraint remains effective. Do not subtract Bimal’s mortgage.')]


if __name__ == '__main__':
    run(__file__, cases)
