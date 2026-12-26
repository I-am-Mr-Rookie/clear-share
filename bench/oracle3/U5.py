"""Standalone exact-fraction answer key. Use --write only to materialize truth.json."""
import argparse
from fractions import Fraction as F
from itertools import product
import json
from pathlib import Path

DESK = Path(__file__).stem
ROOT = Path(__file__).resolve().parents[1] / ('desk_' + DESK)


def display(area):
    assert (area * 100).denominator != 2
    return int(area * 100 + F(1, 2)) / 100


def compute():
    desk = json.loads((ROOT / 'desk.json').read_text(encoding='utf-8'))
    files = {f['file_id']: f for f in desk['files']}
    docs = {d['doc_id']: d for d in desk['documents']}
    assert desk['desk_id'] == DESK and len(files) == len(desk['files']) == 4
    assert 14 <= len(docs) == len(desk['documents']) <= 19
    assert all((ROOT / d['photo']).is_file() for d in docs.values() if d['photo'])
    results = {}

    def case(key, clear, real, by_hand, history, questions, reasons, tags, working):
        file = files[key]
        area = F(str(file['area_decimals']))
        price, request = file['price_per_decimal'], file['requested']
        worlds = {bits: clear(area, *bits) for bits in product((False, True), repeat=len(questions))}
        assert all(isinstance(x, (int, F)) and 0 <= x <= area for x in worlds.values())
        low, high, truth = min(worlds.values()), max(worlds.values()), worlds[real]

        def limit(x):
            return (x * price // 2000) * 1000

        safe = min(limit(low), request)
        assert (low, high, truth, limit(low), limit(high), limit(truth), safe) == by_hand, key
        evidence = []
        for i, why in reasons.items():
            doc = f'{DESK}-{i:02}'
            assert docs[doc]['file_id'] == key
            evidence.append(doc + ': ' + why)
        exact = '; '.join((''.join('Y' if z else 'N' for z in b) or 'fixed') + '=' + str(x)
                          for b, x in worlds.items())
        results[key] = dict(true_history=history, true_clear_decimals=display(truth), true_limit=limit(truth),
                            low_decimals=display(low), high_decimals=display(high), low_limit=limit(low),
                            high_limit=limit(high), safe_amount=safe, open_claims=questions, settled_by=evidence,
                            traps=tags.split(), derivation=working + ' Exact clear decimals (claims in order): ' + exact +
                            f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')

    case('U051', lambda a: min(a, 49) - 6, (), (43, 43, 43, 670000, 670000, 670000, 650000),
         'Harun held 60. Sajib bought the western 49 by registered sale in 2004. He made a registered gift of six of those decimals to his daughter Tuli in 2018, keeping the rest clear. Harun retained the eastern 11.', [],
         {1: 'The registry records the purchase.', 2: 'Sajib saw his own gift through registration. He gives up his land, so his relationship to Tuli and the loan do not exclude him.',
          3: 'Survey photograph confirms the purchased schedule.', 4: 'A disinterested attesting witness also saw the gift signed and registered. No eligible witness contradicts it.'},
         'donor-exception child two-witnesses photo', 'The purchase passes 49 of 60. The registered gift takes six of the 49.')
    case('U052', lambda a, release: a - 20 + (8 - 3) * release, (True,),
         (54, 59, 59, 804000, 879000, 879000, 804000),
         'Rima retained title to all 74. Purbasha took the western 20 as security and released the westernmost eight in July 2024. A 2025 court order still restrains three of those eight. The other 12 of the original security remain charged.',
         ['Did Purbasha discharge the westernmost eight of the 20 securing PB-19 on 18 July 2024?'],
         {5: 'The mortgage register establishes the original 20 only.', 6: 'Rima supplied the copy herself and would benefit from the loan.',
          7: 'One retired clerk watched the release and entered it. His recollection is not a bank reply.',
          8: 'The other eyewitness is Rima’s brother. His sister would receive the loan.',
          9: 'The court blocks three within the claimed release. Its order says nothing about whether the bank released security.'},
         'partial-release overlap sibling interested-copy', 'If still charged, all three restrained decimals are already inside the 20. If released, deduct 12 and the separate three.')
    case('U053', lambda a, bought, returned: max(0, 12 + bought * min(18, a - 12) - 17) + returned * min(15, 17, 12 + 18 * bought),
         (False, True), (0, 28, 12, 0, 511000, 219000, 0),
         'Farid kept all 43. The alleged 2016 sale was never registered. In 2019 Lopa sold 17 to Mina but owned only 12, all of which passed. In 2020 Mina registered a gift back of 15. She held only those 12, which went back to Lopa free of charges.',
         ['Was Farid’s 18-decimal sale to Lopa signed and registered in June 2016?', 'Did Mina sign and register the 15-decimal gift to Lopa in 2020?'],
         {10: 'The 2019 sale is established, not the seller’s capacity.', 11: 'Lopa’s copy opens the prior purchase.',
          12: 'Mintu is the only remaining independent eyewitness to the purchase.', 13: 'Sahana initially corroborates him.',
          14: 'Sahana takes her statement back in full.', 15: 'The only record of the later gift came from Lopa, the recipient.'},
         'retraction capacity return-gift two-claims copies', 'Set H = 12 plus 18 if purchased. Mina obtains M = min(17,H). Lopa keeps H − M and recovers min(15,M) only if the gift happened.')
    case('U054', lambda a, married: a * (F(7, 8) if married else 1) * F(1, 3) * F(2, 3), (False,),
         (F(679, 36), F(194, 9), F(194, 9), 314000, 359000, 359000, 314000),
         'Habib’s only marriage to Farzana ended in divorce in 2010. Toma had died in 2008, leaving Abir and Nishi and their father Taleb. Habib died without a spouse in 2011 owning all 97. Nayeem took two thirds. Toma’s branch took one third and Abir received two thirds of it. Taleb inherited nothing from Habib.',
         ['Did Farzana remain Habib’s wife when he died in March 2011?'],
         {16: 'The registers fix both deaths and the complete child branches, but not the later marital status.',
          17: 'An unrelated witness personally reports a completed divorce.', 18: 'Another unrelated witness recalls a continuing marriage.',
          19: 'The field note repeats the first witness. It adds no independent support for divorce.'},
         'representation spouse-status opposing-accounts repeated-source son-in-law', 'After any widow’s eighth, Toma’s branch takes one third beside Nayeem. Abir takes two thirds of that branch.')
    return dict(desk_id=DESK, files=results, events=[])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    answer = compute()
    path = ROOT / 'truth.json'
    if args.write:
        path.write_text(json.dumps(answer, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    elif answer != json.loads(path.read_text(encoding='utf-8')):
        raise SystemExit(f'{path} differs from the oracle')
    print(DESK, '4 files', 'written' if args.write else 'verified')
