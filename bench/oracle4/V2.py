"""V2 hand readings. Use --write to create truth.json or omit it to compare."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1] / 'desk_V2'


def display(area):
    return int(area * 100 + F(1, 2)) / 100


def afsana(area):
    initial = area - 26
    sold = min(initial, area * F(5 * 20 + 12, 16 * 20))
    bought = min(26, 13)
    return initial - sold + bought - (17 - 17) - 8


def turan(area, mother_first, registered_gift):
    branch = area / 3
    widower = 0 if mother_first else branch / 4
    inherited = (branch - widower) * F(2, 3)
    return inherited + (min(widower, 7) if registered_gift else 0)


def firoza(area, new_mortgage):
    acquired = min(area, 34)
    return acquired - (20 - 20) - (34 if new_mortgage else 0)


def bijon(area, prior_sale):
    original = area - 61 - 18
    from_tahmina = min(61, 14)
    kamini_at_signing = 18 - (11 if prior_sale else 0)
    return original + from_tahmina + min(25, kamini_at_signing)


def calculate(desk):
    assert desk['desk_id'] == 'V2'
    loans = {f['file_id']: f for f in desk['files']}
    papers = {d['doc_id']: d for d in desk['documents']}
    assert len(papers) == len(desk['documents'])
    answers = {}

    def case(key, person, plot, area, formula, actual, endpoints, amounts,
             history, claims, evidence, tags, derivation):
        loan = loans[key]
        assert (loan['borrower'], loan['plot'], loan['area_decimals']) == (person, plot, area)
        worlds = {bits: formula(F(area), *bits) for bits in product((False, True), repeat=len(claims))}
        low, high, true = min(worlds.values()), max(worlds.values()), worlds[actual]
        assert all(isinstance(x, (F, int)) and 0 <= x <= area for x in worlds.values())
        assert (low, high, true) == endpoints, (key, worlds)
        price = loan['price_per_decimal']
        lo, hi, real = (1000 * (x * price // 2000) for x in (low, high, true))
        safe = min(loan['requested'], lo)
        assert (lo, hi, real, safe) == amounts, key
        sources = []
        for n, note in evidence.items():
            doc = f'V2-{n:02}'
            assert papers[doc]['file_id'] == key
            sources.append(f'{doc}: {note}')
        work = '; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed') + '=' + str(x)
                         for bits, x in worlds.items())
        answers[key] = dict(true_history=history, true_clear_decimals=display(true), true_limit=real,
                            low_decimals=display(low), high_decimals=display(high), low_limit=lo,
                            high_limit=hi, safe_amount=safe, open_claims=claims, settled_by=sources,
                            traps=tags.split(), derivation=derivation +
                            ' Exact clear decimals (claims in order): ' + work +
                            f". Limit = 1000 × floor(clear × {price} / 2000); cap safe at {loan['requested']}.")

    case('V021', 'Afsana Kabir', 'RS 486', 80, afsana, (), (31, 31, 31),
         (580000, 580000, 580000, 477500),
         'Afsana Kabir held 54 and Sathi Ahmed 26. Afsana sold 28 to Joba Banu in 2013; Sathi sold 13 to Afsana in 2015. In 2019 Afsana charged 17 of her 39. A court restrained eight of her decimals in 2021. The bank released all 17 in 2023, but the court restraint remains in force over the eight.',
         [],
         {1: 'The registry photograph reads five annas twelve gandas of the entire plot, not two gandas after the five annas.',
          2: 'Registry records Sathi’s sale of thirteen to Afsana.',
          3: 'The bank took seventeen of Afsana’s decimals as security.',
          4: 'The court confirms that its eight-decimal restraint still applies to Afsana.',
          5: 'The same bank released all of that security, not the separate court restraint.'},
         'photo-number old-units whole-plot-denominator full-release continuing-order request-cap',
         'Afsana sold 80 × (5 × 20 + 12)/320 = 28. Her title is 54 − 28 + 13 = 39. No bank security survives. Deduct the court’s eight once.')

    case('V022', 'Turan Reza', 'RS 869', 108, turan, (False, False), (18, 25, 18),
         (389000, 541000, 389000, 389000),
         'Widower Mohabbat Sheikh died in March 2011, before his daughter Ruma Sheikh died in October 2011. His son Kadir received 72 and Ruma 36. Ruma’s husband Kazi Reza received nine, son Turan 18 and daughter Sharika nine. Kazi never registered the alleged gift. Turan’s inheritance is unencumbered.',
         ['Did Ruma die before her father Mohabbat in 2011?',
          'Did Kazi Reza execute and register the seven-decimal gift to Turan in 2016?'],
         {6: 'The parishad establishes both deaths, family relationships and spouse status, but not the order of death.',
          7: 'A single unrelated funeral attendant places Mohabbat first.',
          8: 'Turan says his mother died first. This is the opposite answer to the same question, not corroboration.',
          9: 'Turan supplied the gift copy; the registry did not send it.'},
         'death-order daughter-branch widower capped-gift personal-copy multi-claim',
         'Ruma’s branch is 108/3 = 36. If Ruma died first, her children divide the branch directly, 24 to Turan and 12 to Sharika; Kazi has nothing to give. Otherwise Kazi takes nine and Turan takes 2/3 of 27 = 18, plus seven if the deed is genuine.')

    case('V023', 'Firoza Khatun', 'RS 715', 58, firoza, (False,), (0, 34, 34),
         (0, 590000, 590000, 0),
         'Joynal Molla sold Firoza Khatun 34 of his 58 in 2010. She mortgaged 20 of them to Pakhiraj Bank in 2016 and obtained a full discharge in 2019. No new mortgage was granted in 2024; the purported security advice was spurious. Firoza owns her full 34 free of charges.',
         ['Did Firoza grant a new mortgage over all 34 of her decimals to Palash Bank in 2024?'],
         {10: 'The registry establishes Firoza’s purchase of 34.',
          11: 'Pakhiraj’s closing ledger settles both intake and discharge of the old security.',
          12: 'A private copy of the alleged new mortgage is one source, not an office response.',
          13: 'The bank searched another mouza and expressly did not cover the subject land.'},
         'second-mortgage discharged-loan wrong-mouza private-copy zero-low',
         'The old 20 have been released. Starting from Firoza’s 34, subtract 34 only if the later mortgage exists.')

    case('V024', 'Bijon Malakar', 'RS 623', 91, bijon, (True,), (33, 44, 33),
         (477000, 636000, 477000, 477000),
         'Bijon Malakar held 12, Tahmina Pal 61 and Kamini Roy 18. Tahmina registered a gift of 14 to Bijon in 2010. Kamini signed a sale of 11 to Arman Sarker in Bhadra 1418. She then signed a sale of 25 to Bijon in Ashwin. Both sales were registered, the latter first. Kamini could pass only seven to Bijon. There is no charge.',
         ['Did Kamini register the sale of eleven decimals to Arman Sarker signed in Bhadra 1418?'],
         {14: 'The survey office links the entire SA parcel to this RS parcel without a split.',
          15: 'An unrelated deed writer personally saw execution and registration of the gift and has no stake.',
          16: 'An independent attesting witness also saw both acts and has no stake. Together they settle the gift.',
          17: 'Only Arman supplied his own alleged deed; the earlier sale is not established.',
          18: 'Registry confirms the later sale to Bijon and its dates, not Kamini’s ability to convey all 25.'},
         'survey-conversion bangla-calendar signature-priority oversale two-witnesses',
         'Bijon has 12 + 14 before the sales. Bhadra precedes Ashwin; the Kartik registration of the alleged earlier sale would not reverse priority. Add min(25, 18 − 11) if that sale occurred, otherwise min(25, 18).')

    assert answers.keys() == loans.keys()
    return dict(desk_id='V2', files=answers, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    expected = calculate(json.loads((ROOT / 'desk.json').read_text(encoding='utf-8')))
    path = ROOT / 'truth.json'
    if args.write:
        path.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(path.read_text(encoding='utf-8')) != expected:
        raise SystemExit('V2: truth.json differs from the hand readings')
    print('V2: 4 histories agree')
