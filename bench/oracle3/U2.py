"""python -B U2.py [--write] — check the sealed answers, or first generate them."""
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


def joint_deed(a, hasina, kamrul):
    first = F(34)
    return first + hasina * min(18, a - 18 - first) + kamrul * min(7, F(18))


def prior_sale(a, prior):
    left = a - 19 - 21 * prior
    return 19 + min(15, left)


def retained(a):
    balance = a - 21 - 25
    return balance - min(20, balance) + min(6, F(21))


cases = [
    case(joint_deed, (True, False), (34, 50, 43),
         'Hasina Akter began with 43 and Kamrul Basak with 18. Hasina sold 34 to Rashida Begum in 2011. Her registered 2013 sale promised 18 more but could pass just nine. Kamrul never signed the separate seven-decimal line shown on Rashida’s copy. Rashida kept all 43 without charges.',
         ['Did Hasina Akter execute and register her 18-decimal sale to Rashida Begum in 2013?',
          'Did Kamrul Basak execute and register his seven-decimal sale to Rashida Begum in 2013?'],
         {1:'Direct registered sale of 34 in 2011.', 5:'The search on Hasina omits the registration year of the new deed.',
          9:'The applicant’s private copy attributes different amounts to two distinct sellers. Neither line is confirmed by the registry.',
          13:'The search for Kamrul covers the right year but a different survey.',
          15:'Kamrul denies his own line, not a second transfer or a second independent neutral source.'},
         'multiple-sellers independent-claims oversale survey-mismatch skipped-year',
         'Rashida starts at 34. Add min(18, 43 − 34) for Hasina and min(7, 18) for Kamrul independently.'),
    case(prior_sale, (True,), (27, 34, 27),
         'Kamal Uddin held 19 and Latif Miah 29. Latif signed a sale of 21 to Kiran Pal on 22 December 2011 and another of 15 to Kamal on 6 January 2012. The second was registered in January, the first in February. The December signature prevailed, leaving only eight for Kamal, who retained his combined 27 free.',
         ['Did Latif Miah sign the 21-decimal sale to Kiran Pal on 22 December 2011 and register it in February 2012?'],
         {2:'Kamal’s January transaction is recorded, but its recitation about title is not proof of the seller’s balance.',
          6:'The returned index is by date of registration, not signature. It omits February 2012.',
          10:'One unrelated eyewitness says she saw the earlier signing and the later registration.',
          16:'A second account is only a report of Sajeda’s words.'},
         'signature-priority cross-year registration-gap oversale repeated-witness',
         'Latif had 29 when the disputed deed was signed. Kamal gets his existing 19 plus min(15, 29 − 21 if the earlier sale happened; otherwise 29).'),
    case(lambda a, sale, release: a - 16 * sale - 24 * (not release), (False, True), (32, 72, 72),
         'Rina Saha owned 72 and mortgaged the western 24 in March 2019. Jamal’s purported signed and registered June sale of the eastern 16 never happened. The bank discharged the western security in August 2023. No other encumbrance exists.',
         ['Was Rina Saha’s sale of the eastern 16 decimals to Jamal Saha registered in June 2019?',
          'Did Beltola Cooperative Bank release the western 24 under mortgage B-391 in August 2023?'],
         {3:'The bank’s intake book establishes only the initial western charge.', 7:'Search for sales excludes June 2019.',
          11:'The original image identifies the eastern 16. This copy came from the purported buyer, not the registry.',
          17:'The borrower alone supplied the release copy; no bank status record accompanies it.'},
         'photo-number mortgage-release personal-copy disjoint-areas multiple-claims',
         'The eastern and western strips do not overlap. From 72 subtract 16 for the sale and 24 unless released.'),
    case(retained, (), (6, 6, 6),
         'Nobin Mia owned 59. Registered sales to Farid Ali and Farzana Begum passed 21 and 25. A 2014 registered sale to Nahar Bibi for 20 passed the last 13. Farid later registered a gift of six back to Nobin, who retained those six free. The 2014 shortfall did not attach to later acquisitions.', [],
         {4:'The registry records both early sales.', 8:'A general index search lacks 2014 but says nothing against a direct extract.',
          12:'The specific registered deed covers the 2014 sale.', 14:'A later registered gift returns six to Nobin.',
          18:'A purchaser’s view of her entitlement is not a further conveyance.'},
         'later-acquisition exhausted-title oversale specific-register',
         '59 − 21 − 25 leaves 13. The sale passes min(20, 13); the subsequent six-decimal gift stays with Nobin.')]


if __name__ == '__main__':
    run(__file__, cases)
