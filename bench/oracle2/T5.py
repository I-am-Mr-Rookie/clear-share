"""Compute the sealed T5 key; pass --write to materialize it instead of comparing."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path


DESK = 'T5'
FOLDER = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def shown(n):
    assert (n * 100).denominator != 2
    return int(n * 100 + F(1, 2)) / 100


def answer(file, docs, *, clear, actual, by_hand, history, questions, evidence, tags, working):
    area = F(str(file['area_decimals']))
    assert len(actual) == len(questions) <= 2
    worlds = {bits: clear(area, *bits) for bits in product((False, True), repeat=len(questions))}
    assert all(isinstance(value, (int, F)) and 0 <= value <= area for value in worlds.values())
    low, high, truth = min(worlds.values()), max(worlds.values()), worlds[actual]
    price = file['price_per_decimal']
    requested = file['requested']

    def limit(n):
        return (n * price // 2000) * 1000

    safe = min(requested, limit(low))
    assert (low, high, truth, limit(low), limit(high), limit(truth), safe) == by_hand, file['file_id']
    reasons = []
    for index, reason in evidence.items():
        key = f'{DESK}-{index:02}'
        assert docs[key]['file_id'] == file['file_id']
        reasons.append(f'{key}: {reason}')
    values = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(value)
                       for bits, value in worlds.items())
    return dict(true_history=history, true_clear_decimals=shown(truth), true_limit=limit(truth),
                low_decimals=shown(low), high_decimals=shown(high), low_limit=limit(low),
                high_limit=limit(high), safe_amount=safe, open_claims=questions, settled_by=reasons,
                traps=tags.split(), derivation=f'{working} Exact clear decimals (claims in order): {values}. '
                f'Limit = 1000 × floor(clear × {price} / 2000); cap safe at {requested}.')


def compute():
    desk = json.loads((FOLDER / 'desk.json').read_text(encoding='utf-8'))
    files = {f['file_id']: f for f in desk['files']}
    docs = {d['doc_id']: d for d in desk['documents']}
    assert desk['desk_id'] == DESK and len(files) == len(desk['files']) == 4
    assert len(docs) == len(desk['documents']) and all(d['file_id'] in files for d in docs.values())
    assert all((FOLDER / d['photo']).is_file() for d in docs.values() if d['photo'])
    results = {}
    results['T051'] = answer(files['T051'], docs,
        clear=lambda a: 13 + min(a - 13, 19) - 7, actual=(),
        by_hand=(25, 25, 25, 370000, 370000, 370000, 328000),
        history='Masuma Akter held 54 and her husband Emran Haque held 13. She gave him 19 of hers by a registered gift in 2017. In 2024 the court restrained seven of his original decimals. The order is current. There was no sale to a fish merchant.',
        questions=[],
        evidence={1: 'Masuma saw her own gift through registration. She gives up her own land, so the marriage does not disqualify her.',
                  2: 'An unrelated second witness independently saw both signing and registration.',
                  3: 'The court photograph controls: the order still covers seven, not nine.',
                  4: 'The market story has no first-hand source.'},
        tags='donor-exception spouse first-hand rumour injunction photo-number',
        working='Emran had 13, received 19 out of 54, and cannot mortgage seven: 13 + 19 − 7.')
    results['T052'] = answer(files['T052'], docs,
        clear=lambda a, release: min(37, a) - 26 + 14 * release, actual=(True,),
        by_hand=(11, 25, 25, 190000, 431000, 431000, 190000),
        history='Nupur Biswas bought 37 from Bimal Roy in 2015 and mortgaged 26 of the purchase in 2018. The bank released the westernmost 14 of those 26 in 2023, retaining security on the remaining 12. The slip carried by her father is genuine.',
        questions=['Did the bank release 14 of the 26 decimals securing Nupur’s loan HB-62 in 2023?'],
        evidence={5: 'Direct register entries establish the purchase and the original charge, not its later status.',
                  6: 'The customer copy counts only as the person who brought it.',
                  7: 'The carrier is Nupur’s father, with an interest through his child. His message is not a new source.',
                  8: 'One independent witness personally handled the release.',
                  9: 'The second apparent eyewitness is Tuhin.',
                  10: 'Tuhin withdraws the entire account, not a denial of the release.'},
        tags='partial-release personal-copy parent retraction same-source',
        working='The sale passed 37. Deduct 26 and restore 14 only if the release happened.')
    results['T053'] = answer(files['T053'], docs,
        clear=lambda a, sale: (a - 17 * sale) / 4, actual=(True,),
        by_hand=(19, F(93, 4), 19, 402000, 492000, 402000, 402000),
        history='Shahana Karim registered the 2011 sale of 17 to Zafar Mallik. The private index reader missed the entry. Shahana died in 2014 still married to Anwar Naim. He received a quarter of her remaining 76. Their son and daughter shared the rest two to one. There were no charges.',
        questions=['Did Shahana register the 17-decimal sale to Zafar before her death?'],
        evidence={11: 'The family record establishes the death and surviving husband and children.',
                  12: 'One disinterested eyewitness saw the sale signed and registered.',
                  13: 'An independent second person also witnessed it.',
                  14: 'A disinterested person who personally searched the complete register contradicts them. This is not an office reply.'},
        tags='opposing-witness no-majority private-search husband pre-death-sale',
        working='The estate is 93 or 93 − 17; the surviving husband receives one quarter of that estate.')
    results['T054'] = answer(files['T054'], docs,
        clear=lambda a, sumon, ratan: max(F(0), 12 + 20 * sumon + 9 * ratan - 18), actual=(True, False),
        by_hand=(0, 23, 14, 0, 422000, 257000, 0),
        history='Arko Dhar started with 12. Sumon Barua held 48 and Ratan Pal 21. Sumon registered a gift of 20 to Arko. Ratan never joined; the extra line in the customer print is false. In 2021 Arko conveyed 18 to Nishi Sen. He retained 14 free of restrictions.',
        questions=['Did Sumon give Arko 20 decimals by registered deed 826/2019?',
                   'Did Ratan give Arko nine decimals by the same registered deed?'],
        evidence={15: 'The joint gift print is Arko’s own evidence; each grant is a separate question.',
                  16: 'One disinterested person saw only Sumon’s execution and registration. She cannot speak for Ratan.',
                  17: 'The supplier would get paid from this loan, so cannot provide independent corroboration.',
                  18: 'The registry image shows the later sale of 18, effective only up to what Arko then held.'},
        tags='joint-deed personal-copy financial-interest capped-resale photo-number',
        working='Sumon can give all 20 and Ratan all nine if their respective grants are real. From 12 plus valid grants, subtract the lesser of 18 and the resulting holding.')
    return dict(desk_id=DESK, files=results, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    expected = compute()
    target = FOLDER / 'truth.json'
    if args.write:
        target.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    elif json.loads(target.read_text(encoding='utf-8')) != expected:
        raise SystemExit(f'{target} differs from the oracle')
    print(DESK, len(expected['files']), 'files', 'written' if args.write else 'verified')
