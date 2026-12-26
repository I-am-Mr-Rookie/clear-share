"""python -B V1.py [--write] — check the sealed answers, or first generate them."""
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


def widower(a, wife_first):
    husband, wife = F(13), F(17)
    father = a - husband - wife
    branch = father * F(7, 8) / 4
    estate = wife if wife_first else wife + branch
    return husband + estate / 4


def bought_from_heirs(a, second_son, daughter_sale):
    unit = a * F(3, 4) / (3 + 2 * second_son)
    son_sale = min(46, 2 * unit)
    return son_sale + daughter_sale * min(26, unit)


def gift_and_release(a, final_release):
    fraction = F((2 * 20 + 10) * 4 + 2, 16 * 20 * 4)
    gift = min(a - 25, a * fraction)
    return 25 + gift - (0 if final_release else 17 - 9)


cases = [
    case(widower, (False,), ('69/4', '45/2', '45/2'),
         'Nabil Mazumder held 13, his wife Lubna Kader held 17 and her father Kader Bari held 96. Kader died in February 2007 before Lubna died in May 2009. His wife Jamila took 12. His son Tushar took 42, and his daughters Lubna and Hira each took 21. Lubna left 38 to her husband and children: Nabil took 9.5, Russel 19 and Afsana 9.5. Nabil kept his combined holding free.',
         ['Did Lubna Kader die before her father Kader Bari?'],
         {1:'The household book records both deaths on different dates and Kader’s wife and three children, but not which death came first.',
          5:'Lubna’s surviving husband and both living children are established.',
          9:'One unrelated witness places Lubna first.',
          13:'A different unrelated witness places Kader first. Neither account has a second independent source.'},
         'death-order surviving-husband existing-title substitution',
         'Kader’s daughter branch = 96 × 7/8 × 1/4 = 21. If Lubna died first, her children take the 21 directly, not Nabil. Otherwise the 21 entered her estate. Nabil keeps his 13 plus 1/4 of 17 or 38.'),
    case(lambda a: 6 + min(31, a - 6 - 26), (), (29, 29, 29),
         'Maya Kundu held six and Pranab Kundu held 49. Pranab signed a gift of 26 to Anupam Dey on 10 May 2018 and registered it in July. His sale of 31 to Maya signed in June, though registered before the gift, could pass only 23. Maya’s 29 remains clear.', [],
         {2:'Direct record gives Maya’s purchase and execution date. The recital of his original holding is not proof of his later balance.',
          6:'The independent deed writer personally witnessed the gift’s signing and registration.',
          10:'A second unrelated eyewitness independently confirms both acts. Neither witness gains and no disinterested first-hand account contradicts them.',
          14:'The field assistant reports only an untraceable rumour, not another transfer.'},
         'two-independent-witnesses deed-recital signature-priority oversale hearsay',
         'Pranab held 55 − 6 = 49. Registration makes the May gift effective before the June sale. Maya adds min(31, 49 − 26) to her own six.'),
    case(bought_from_heirs, (True, True), ('192/5', 72, '288/5'),
         'Latifa Kazi died in 2015 owning 128. Husband Siraj took 32, sons Jisan and Parag took 38.4 each, and daughter Dana took 19.2. Parag was born outside Mirzapur. Jisan registered a sale of 46 and Dana registered a separate sale of 26 to Sobuj Mondal. Neither had land beyond the inheritance, so Sobuj received 38.4 and 19.2 respectively, free of charges.',
         ['Was Parag Kazi a second surviving son of Latifa Kazi?', 'Did Dana Kazi execute and register the 26-decimal sale to Sobuj Mondal in 2020?'],
         {3:'The office establishes death, husband and two local children, not children born elsewhere.',
          7:'Jisan’s registered deed proves the undertaking to sell 46, not that he had 46.',
          11:'One unrelated attendant places Parag’s birth outside the register and identifies him as living.',
          15:'Dana’s deed is a copy delivered by its buyer, who gains from it.',
          17:'The direct negative search omits the alleged registration year.'},
         'additional-son partial-register two-seller-caps private-copy missing-year',
         'Children share 128 × 3/4 = 96. Let u = 96/3 without Parag or 96/5 with him. Sobuj receives min(46, 2u) from Jisan, plus min(26, u) if Dana sold.'),
    case(gift_and_release, (False,), ('643/20', '803/20', '643/20'),
         'Mahua Alam owned 25 and Imtiaz Alam owned 71. Mahua mortgaged 17 of her original holding in 2014. Imtiaz gave her 2 anna 10 ganda 2 kara of the full plot in 2017, adding 15.15. Karatoa Bank released nine in 2021. The private 2024 discharge copy is inaccurate and the remaining eight are still charged.',
         ['Did Karatoa Bank release the remaining eight decimals under mortgage K-613 in August 2024?'],
         {4:'The registered gift image gives two annas, ten gandas and two karas of the whole plot, not of Imtiaz’s individual share.',
          8:'Direct bank record of the mortgage on 17 from Mahua’s original holding.',
          12:'The 2021 entry releases only nine and the supplied ledger ends in 2021.',
          16:'The later discharge is a personal copy from the borrower, not a direct response from the bank.'},
         'old-units photo-number partial-release personal-copy',
         'Gift = 96 × (2 × 80 + 10 × 4 + 2)/1280 = 303/20. Add 25, then deduct 17 − 9 unless the final discharge occurred.')]


if __name__ == '__main__':
    run(__file__, cases)
