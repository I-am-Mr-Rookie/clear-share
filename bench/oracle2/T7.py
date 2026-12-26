"""Run with --write to materialize the answer key; omit it to check the saved key."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path


def old(anna, ganda, kara, kranti):
    return F(((anna * 20 + ganda) * 4 + kara) * 3 + kranti, 3840)


def case(land, actual, bounds, history, claims, settled, tags, working):
    return dict(land=land, actual=actual, bounds=tuple(map(F, bounds)), true_history=history,
                open_claims=claims, settled_by=settled, traps=tags.split(), derivation=working)


def grandson(area, alif):
    residue = (area - 11) * F(7, 8)
    nupa_branch = residue / 3
    return nupa_branch * 2 / (3 + 2 * alif)


def east_strip(area, bank_release, order_vacated):
    # Both surviving schedules run inward from the same eastern boundary.
    charged = 29 - 13 * bank_release
    restrained = 0 if order_vacated else 21
    return area - max(charged, restrained)


def nephew(area):
    aunt = area - 12
    return 12 + aunt * old(5, 11, 2, 1) - 8


def joint_sale(area, jatin, romel):
    return jatin * min(26, 38 - 25) + romel * min(32, area - 38)


cases = [
    case(grandson, (True,), ('273/20', '91/4', '273/20'),
         'Ekram Rauf sold 11 of 128 to the growers’ society in 2010 and died in 2018. His wife Afia Noor survived him. Son Imon and the branch of his late daughter Nupa shared the residue 2:1. Nupa died in 2015 leaving her husband and three children: Nibir, Jui and Alif. Alif lived outside the ward. Only the children took her branch, in weights 2:1:2. Nibir retained his interest free.',
         ['Was Alif Hasan a second son of Nupa who survived Ekram?'],
         {1:'The society bought 11 before the death.', 2:'Death dates, surviving wife, two child branches and Nupa’s husband.', 3:'Nibir and Jui recorded; only children resident in this ward are covered.', 4:'One delivery attendant knows Alif firsthand.', 5:'The message repeats that same attendant, not a new witness.'},
         'predeceased-daughter representation local-register repeated-source prior-sale',
         'The widow takes 1/8 of 117. Nupa’s branch receives 117 × 7/8 × 1/3, with no share for her husband. Nibir receives 2/3 or 2/5 of that branch.'),
    case(east_strip, (True, False), (35, 48, 43),
         'Harun Kader retained the whole 64. The bank mortgaged the eastern 29 in 2016 and discharged the inner 13 in 2022, retaining the outer 16. The court’s 2020 restraint on the eastern 21 was never lifted; the 2024 application failed. The restrained land includes all the remaining security.',
         ['Did the bank release the westernmost 13 of its 29 in August 2022?', 'Did the court vacate its order in February 2024?'],
         {6:'The bank’s entry covers the original 29 only.', 7:'The photographed court schedule says eastern 21; the transcript reverses the direction.', 8:'Only Harun supplies the release copy.', 9:'One visitor asserts that the order was lifted.'},
         'overlap partial-release court photo-direction personal-copy',
         'Subtract the union of the two eastern strips from 64. The bank strip is 29 or 16; the court strip is 21 or zero. The longer strip contains the shorter.'),
    case(nephew, (), ('1851/128',) * 3,
         'Mapia Kabir held 30 and her nephew Wali Kabir 12. In 2011 she gave him 1339/3840 of her own interest by registered gift. Wali sold eight by registered deed in 2017. His later agreement with Ruma never became a sale. Nothing restricts his remaining share.', [],
         {11:'The deed measures the fraction against Mapia’s own 30.', 12:'Wali then sold eight.', 13:'Ruma’s initial sale account was withdrawn.', 14:'Ruma retracts it and identifies an agreement only.'},
         'legacy-units personal-denominator rounding-boundary retraction agreement',
         '12 + 30 × (5×240 + 11×12 + 2×3 + 1)/3840 − 8. Use the exact fraction, not 14.46, for the limit.'),
    case(joint_sale, (True, True), (0, 34, 34),
         'Jatin Roy sold 25 of his 38 to Tuli in 2013. In 2021 he and Romel Halder both signed and registered their respective sales to Ripu Roy on one instrument. Jatin could pass only 13 of the stated 26, Romel only 21 of the stated 32. Ripu kept both undivided interests free.',
         ['Did Jatin execute and register his 26-decimal sale to Ripu?', 'Did Romel execute and register his 32-decimal sale to Ripu?'],
         {15:'Jatin had already sold 25.', 16:'The purchaser’s copy is not a registry return; each seller’s line is separate.', 17:'One disinterested witness saw both transactions.', 18:'The other witness stands to collect a debt out of the loan.', 19:'The search covers a different mouza.'},
         'joint-deed two-sellers oversale financial-gain wrong-mouza misfiled',
         'Add min(26,38−25) for Jatin if his sale holds and min(32,59−38) for Romel if his sale holds. Neither can supply the other’s deficit.')]


def display(area):
    return int(area * 100 + F(1, 2)) / 100


def solve(file, reading, docs, desk_id):
    area = F(str(file['area_decimals']))
    price, request = file['price_per_decimal'], file['requested']
    choices = product((False, True), repeat=len(reading['open_claims']))
    worlds = {bits: reading['land'](area, *bits) for bits in choices}
    low, high = min(worlds.values()), max(worlds.values())
    actual = worlds[reading['actual']]
    assert all(type(x) in (F, int) and F(100*x).denominator != 2 for x in worlds.values())
    assert 0 <= low <= high <= area and (low, high, actual) == reading['bounds'], file['file_id']

    def limit(clear):
        return 1000 * (clear * price // 2000)

    trace = []
    for number, reason in reading['settled_by'].items():
        source = f'{desk_id}-{number:02}'
        assert source in docs
        trace.append(f'{source}: {reason}')
    exact = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(x)
                      for bits, x in worlds.items())
    return dict(true_history=reading['true_history'], true_clear_decimals=display(actual),
                true_limit=limit(actual), low_decimals=display(low), high_decimals=display(high),
                low_limit=limit(low), high_limit=limit(high), safe_amount=min(request, limit(low)),
                open_claims=reading['open_claims'], settled_by=trace, traps=reading['traps'],
                derivation=reading['derivation'] + ' Exact clear decimals (claims in order): ' + exact +
                f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    program = Path(__file__).resolve()
    folder = program.parent.parent / ('desk_' + program.stem)
    desk = json.loads((folder / 'desk.json').read_text(encoding='utf-8'))
    assert desk['desk_id'] == program.stem
    docs = {d['doc_id'] for d in desk['documents']}
    assert len(docs) == len(desk['documents'])
    assert all((folder / d['photo']).is_file() for d in desk['documents'] if d['photo'])
    ids = [f'T{int(program.stem[1:]):02}{i}' for i in range(1, 5)]
    assert all(row['file_id'] in ids for row in desk['documents'] + desk['people'])
    files = {f['file_id']: f for f in desk['files']}
    assert set(files) == set(ids) and len(desk['files']) == 4
    roots = {key: solve(files[key], c, docs, program.stem) for key, c in zip(ids, cases, strict=True)}
    expected = dict(desk_id=program.stem, files=roots, events=[])
    output = folder / 'truth.json'
    if args.write:
        output.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(output.read_text(encoding='utf-8')) != expected:
        raise SystemExit(f'{output} differs from the computed key')
    print(program.stem, len(roots), 'files agree')


if __name__ == '__main__':
    main()
