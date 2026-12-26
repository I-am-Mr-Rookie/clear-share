"""Use --write to save the key, or no arguments to compare against the saved key."""
import argparse
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path


def zaman(area, earlier_sale):
    rina = area - 15 - 24 * earlier_sale
    nabil = rina * F(3, 4) * F(2, 3)
    return 15 + rina / 4 + min(38, nabil)


def asma(area):
    gift = F(((7 * 20 + 9) * 4 + 2) * 3 + 2, 16 * 20 * 4 * 3)
    return min(58, area * (1 - gift))


def jhuma(area, lifted, sold):
    return area - (23 - 8) - 19 * (not lifted) - 12 * sold


def ejaz(area, hakim_first, gift):
    branch = area * F(7, 8) / 3
    husband = branch / 4 if hakim_first else F(0)
    son = branch - husband
    return husband + gift * min(31, son)


# Each independent hand reading includes the exact clear land and whole-Taka
# limit for every possible world, in order N, Y or NN, NY, YN, YY.
CASES = {
    'V041': dict(
        borrower='Zaman Mir', plot=('Kachua', 'RS 592'), start=(15, 88), land=zaman,
        actual=(True,), hand=[(63 + 12, 894000), (63, 751000)], safe=751000,
        history='Zaman held 15 and his wife Rina 88. Rina sold 24 to Mizan in 2013, then died in 2017 still married to Zaman. Of her 64, Zaman inherited 16, Nabil 32 and Ronita 16. Nabil registered a sale of 38 to Zaman in 2021, passing only his 32. Zaman retained all three components free.',
        claims=['Did Rina register the 2013 sale of 24 decimals to Mizan in Kachua RS 592?'],
        evidence={1:'The family register fixes death, marriage and the two living children.',
                  2:'Mizan claims his own purchase. He would acquire land, and he is the only source for it.',
                  3:'Ranju personally saw Nabil execute and register the 38-decimal sale; he has no stake.',
                  4:'Hasi independently saw the same execution and registration without gain. Together they settle Nabil’s sale.',
                  5:'The negative Kachua search stops in 2012, before Rina’s alleged sale.'},
        traps='prior-sale surviving-husband two-witnesses oversale search-years',
        working='Let E be 88 or 64. Zaman keeps 15, inherits E/4, then buys min(38, (3E/4) × 2/3) from Nabil.'),
    'V042': dict(
        borrower='Asma Shah', plot=('Narikelbaria', 'RS 592'), start=(96,), land=asma,
        actual=(), hand=[('511/10', 698000)], safe=590000,
        history='Reba owned 96. She signed a gift of 1796/3840 of the entire plot to Piyal on 13 May 2014. Before that gift was registered she signed a sale of 58 to Asma. Both were registered. The earlier gift took 44.9 and Asma received the remaining 51.1. Lopa never received a subsequent deed and there is no charge.',
        claims=[],
        evidence={6:'Registered sale to Asma: signed on 25 May 2014.',
                  7:'The registry photograph gives seven annas, not six. The gift was signed on 13 May, before the sale, despite later registration.',
                  8:'Lopa originally asserted a purchase from Asma.',
                  9:'Lopa withdrew her whole account; her only paper was a proposed agreement for another plot.'},
        traps='photo-number signed-before-registered legacy-units oversale retraction misfiled',
        working='The earlier gift uses 7×240 + 9×12 + 2×3 + 2 = 1796 kranti. Asma gets min(58, 96 − 96 × 1796/3840).'),
    'V043': dict(
        borrower='Jhuma Ray', plot=('Shalgaria', 'RS 310'), start=(67,), land=jhuma,
        actual=(True, True), hand=[(33, 551000), (21, 351000), (52, 869000), (40, 669000)], safe=351000,
        history='Jhuma mortgaged the southern 23 to Lohai Bank in 2014. The court barred transfer of the northern 19 in 2018, then lifted that order in 2020. The bank released eight in 2021. In 2022 Jhuma sold the separate central 12 to Sujit by registered deed. Jhuma owns 55 of which 15 remain charged.',
        claims=['Was the restraint in suit 64/18 lifted in July 2020?',
                'Did Jhuma register the sale of the separate middle 12 decimals to Sujit in 2022?'],
        evidence={10:'Bank records the original mortgage of 23.',
                  11:'Court order covers the northern 19, outside the collateral. This is the original order only.',
                  12:'Bank confirms eight released and fifteen still secured.',
                  13:'The purported discharge of the court order comes from Jhuma alone, not from the court.',
                  14:'Sujit alone asserts his purchase and would acquire the land. His strip is outside both schedules.'},
        traps='partial-release court personal-copy disjoint-schedules independent-claims',
        working='The live mortgage blocks 23−8. Deduct a further 19 unless the order was lifted, and 12 if the sale took place. All three deductions concern different land.'),
    'V044': dict(
        borrower='Ejaz Miah', plot=('Udaypara', 'RS 951'), start=(120,), land=ejaz,
        actual=(False, True), hand=[(0, 0), (31, 647000), ('35/4', 182000), (35, 731000)], safe=0,
        history='Naila died in 2011 before her father Hakim, who died in 2012 owning 120. Hakim’s wife Sajeda received 15 and son Badsha 70. Naila’s only son Tahmid represented her and received 35, with no share for her husband Ejaz. Tahmid registered a gift of 31 to Ejaz in 2023. Ejaz has no other interest or encumbrance.',
        claims=['Did Hakim die before Naila rather than after her?',
                'Did Tahmid register the gift of 31 decimals to Ejaz in 2023?'],
        evidence={15:'The family register establishes the relationships, surviving spouses and both deaths, but not their order.',
                  16:'A burial attendant recalls Naila dying first, from personal attendance without gain.',
                  17:'A second disinterested person recalls the opposite order firsthand. Neither account settles it.',
                  18:'Ejaz supplies the only copy of his claimed gift. He gains land and it did not come from the registry.',
                  19:'An unattributed rumour without personal knowledge is not another claim.'},
        traps='death-order predeceased-daughter spouse-exclusion representation conflicting-witnesses gift-cap hearsay',
        working='After Sajeda takes 1/8, the daughter branch is 120 × 7/8 × 1/3 = 35. If Hakim died first Ejaz takes 35/4 from Naila and Tahmid takes the remainder; otherwise Tahmid alone takes 35. Add min(31, Tahmid’s holding) to Ejaz only if the gift holds.')
}


def display(x):
    return int(100 * x + F(1, 2)) / 100


def answer(file, case, papers):
    assert file['borrower'] == case['borrower']
    assert (file['mouza'], file['plot']) == case['plot']
    area = F(str(file['area_decimals']))
    assert area == sum(case['start'])
    price, requested = file['price_per_decimal'], file['requested']
    worlds = {}
    choices = product((False, True), repeat=len(case['claims']))
    for flags, (expected, limit) in zip(choices, case['hand'], strict=True):
        clear = case['land'](area, *flags)
        assert clear == F(expected) and 0 <= clear <= area, (file['file_id'], flags)
        assert (clear * 100).denominator != 2
        computed = (clear * price // 2000) * 1000
        assert computed == limit, (file['file_id'], flags, computed)
        worlds[flags] = clear, computed
    low, lower = min(worlds.values())
    high, upper = max(worlds.values())
    actual, actual_limit = worlds[case['actual']]
    safe = min(requested, lower)
    assert safe == case['safe']
    citations = []
    for n, reason in case['evidence'].items():
        doc = f'V4-{n:02}'
        assert doc in papers
        citations.append(f'{doc}: {reason}')
    trace = '; '.join((''.join('Y' if x else 'N' for x in bits) or 'fixed') + '=' + str(clear)
                      for bits, (clear, _) in worlds.items())
    return dict(true_history=case['history'], true_clear_decimals=display(actual), true_limit=actual_limit,
                low_decimals=display(low), high_decimals=display(high), low_limit=lower, high_limit=upper,
                safe_amount=safe, open_claims=case['claims'], settled_by=citations, traps=case['traps'].split(),
                derivation=case['working'] + ' Exact clear decimals (claims in order): ' + trace +
                f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {requested}.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    folder = Path(__file__).resolve().parents[1] / 'desk_V4'
    desk = json.loads((folder / 'desk.json').read_text(encoding='utf-8'))
    files = {f['file_id']: f for f in desk['files']}
    assert desk['desk_id'] == 'V4' and files.keys() == CASES.keys() and len(desk['files']) == 4
    papers = {d['doc_id'] for d in desk['documents']}
    assert len(papers) == len(desk['documents']) == 19
    assert all(d['file_id'] in files for d in desk['documents'] + desk['people'])
    photos = [folder / d['photo'] for d in desk['documents'] if d['photo']]
    assert len(photos) == 1 and photos[0].is_file()
    results = {k: answer(files[k], c, papers) for k, c in CASES.items()}
    expected = dict(desk_id='V4', files=results, events=[])
    output = folder / 'truth.json'
    if args.write:
        output.write_text(json.dumps(expected, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    if json.loads(output.read_text(encoding='utf-8')) != expected:
        raise SystemExit('V4 saved key differs')
    print('V4: 4 files agree')


if __name__ == '__main__':
    main()
