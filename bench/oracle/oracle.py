"""python -B oracle.py --pack '.../Data Pack.zip' [S01 ...]
Use --write only to materialize truth.json from the hand readings.
Never reads app output, uses a model, or guesses facts from text.
"""
import argparse
from fractions import Fraction as F
from itertools import product
from pathlib import Path
from runpy import run_path
import json
import zipfile

ROOT = Path(__file__).resolve().parent.parent
HALF = F(1, 2)


def old(anna, ganda=0, kara=0, kranti=0):
    return F(((anna*20 + ganda)*4 + kara)*3 + kranti, 3840)


def display(area):
    # Round to hundredths, ties up. Never feed displayed land into a limit.
    return int(area*100 + HALF)/100


def limit(area, price, rate=HALF):
    return (area*price*rate // 1000)*1000


def figures(file, worlds, rate=HALF):
    low, high = min(worlds), max(worlds)
    assert 0 <= low <= high <= F(str(file['area_decimals']))
    price = file['price_per_decimal']
    lo, hi = limit(low, price, rate), limit(high, price, rate)
    return dict(low_decimals=display(low), high_decimals=display(high),
                low_limit=lo, high_limit=hi, safe_amount=min(lo, file['requested']))


def enumerate_worlds(file, case):
    owned, truth, endpoints = case['land'], case['actual'], case['bounds']
    assert len(truth) == len(case['open_claims'])
    area = F(str(file['area_decimals']))
    worlds = {key: owned(area, *key) for key in product((False, True), repeat=len(truth))}
    assert all(type(x) in (F, int) for x in worlds.values())
    assert all(F(100*x).denominator != 2 for x in worlds.values()), 'Ambiguous rounding tie'
    assert (min(worlds.values()), max(worlds.values()), worlds[truth]) == tuple(map(F, endpoints)), (file['file_id'], worlds, endpoints)
    return worlds


def practice(pack):
    with zipfile.ZipFile(pack) as z:
        def load(name):
            return json.loads(z.read('Data Pack/desk_A/' + name + '.json'))
        a = load('desk')
        answers = load('answers_A')
        checks = load('check_results_A')
    # The first deed in A2 was signed in Falgun before 3 March. A3 adds
    # Alim's sale, capped by his own share. The call corroborates Alim.
    cases = [
        (lambda a, daughter: a*F(7,8)*2/(2+daughter), (True,), (28,42,28)),
        (lambda a, released: min(a,40) - (0 if released else 15), (True,), (25,40,40)),
        (lambda a, son_first: a*F(2,5)*(1 if son_first else F(7,8)) + min(40,a*F(2,5)), (True,), (60,64,64))]
    files = {f['file_id']: f for f in a['files']}
    worlds = {key: enumerate_worlds(f, dict(land=fn, actual=truth, bounds=bounds, open_claims=['?']))
              for (key, f), (fn, truth, bounds) in zip(files.items(), cases, strict=True)}
    def score(key, resolved=False):
        f = files[key]
        subset = [worlds[key][True,]] if resolved else worlds[key].values()
        r = figures(f, subset)
        return dict(r, best_case_amount=min(f['requested'],r['high_limit']))
    assert {k: score(k) for k in files} == answers['at_start']
    assert {k: score(c['file_id'], k != 'A2-K2') for k,c in checks.items()} == answers['after_each_check']
    assert {'A3': score('A3', True)} == answers['after_call_to_A_P2']
    print('A: initial, four check results and call agree')


def case(land, actual, bounds, history, claims, settled, tags, working):
    return dict(land=land, actual=tuple(actual), bounds=bounds, true_history=history,
                open_claims=claims, settled_by=settled, traps=tags.split(), derivation=working)


def event(sender, kind, text, why, changes, apply=True):
    return dict(given_by=sender, kind=kind, typed_text=text, why=why, changes=changes, apply=apply)


def evaluate(path, write):
    folder = ROOT / ('desk_' + path.stem)
    desk = json.loads((folder/'desk.json').read_text('utf-8'))
    assert desk['desk_id'] == path.stem
    h = run_path(str(path), init_globals=dict(F=F, old=old, case=case, event=event))
    files = {f['file_id']: f for f in desk['files']}
    ids = {d['doc_id'] for d in desk['documents']}
    assert len(files) == 4 and len(ids) == len(desk['documents'])
    assert all(d['file_id'] in files for d in desk['documents'] + desk['people'])
    assert all((folder/d['photo']).is_file() for d in desk['documents'] if d['photo'])
    roots, worlds = {}, {}
    for (key, f), c in zip(files.items(), h['cases'], strict=True):
        w = worlds[key] = enumerate_worlds(f, c)
        actual = w[c['actual']]
        result = figures(f, w.values())
        true_limit = limit(actual, f['price_per_decimal'])
        assert result['low_limit'] <= true_limit <= result['high_limit']
        reasons = []
        for doc, reason in c['settled_by'].items():
            name = f'{path.stem}-{doc:02}'
            assert name in ids
            reasons.append(name + ': ' + reason)
        work = '; '.join((''.join('Y' if bit else 'N' for bit in bits) or 'fixed')+'='+str(x) for bits,x in w.items())
        roots[key] = dict(true_history=c['true_history'], true_clear_decimals=display(actual),
                          true_limit=true_limit, **result, open_claims=c['open_claims'], settled_by=reasons,
                          traps=c['traps'], derivation=c['derivation'] + ' Exact clear decimals (claims in order): ' + work +
                          f". Limit = 1000 × floor(clear × {f['price_per_decimal']} / 2000); cap safe at {f['requested']}.")
    events = []
    for kind in ('paper', 'circular'):
        e = h[kind]
        assert e['apply'] or not e['changes']
        results = {}
        for i,(key,f) in enumerate(files.items(),1):
            w = worlds[key]
            rate = HALF
            if i in e['changes']:
                change = e['changes'][i]
                if kind == 'paper':
                    # Event evidence fixes the indicated independent claims.
                    w = {bits:x for bits,x in w.items() if all(bits[j]==v for j,v in change.items())}
                    assert h['cases'][i-1]['actual'] in w and len(w) < len(worlds[key])
                else:
                    rate = change
                    assert isinstance(rate,F) and 0 < rate < 1
            results[key] = figures(f, w.values(), rate)
        assert e['apply'] == any(any(roots[k][field] != val for field,val in r.items()) for k,r in results.items())
        item = dict(given_by=e['given_by'], received_on=h['received'], kind=e['kind'], typed_text=e['typed_text'], photo=None)
        events.append(dict(event_id=path.stem+'-'+kind[0].upper(),type=kind,input=item,
                           expect=dict(apply=e['apply'], files=results),why=e['why']))
    expected = dict(desk_id=path.stem, files=roots, events=events)
    output = folder/'truth.json'
    if write:
        output.write_text(json.dumps(expected, ensure_ascii=False, indent=2)+'\n', encoding='utf-8')
    saved = json.loads(output.read_text('utf-8'))
    assert saved == expected, path.stem
    check_endpoints(saved, files, h['cases'])
    print(path.stem, '4 histories and both events agree')


# Second pass: manually reduced endpoints, independent of the claim enumeration.
# Each pair records the changed range after the paper; each percentage list is
# the four rates effective after accepting or refusing the circular in isolation.
ENDPOINTS = {
    'S01': ({3: (46,46)}, [45,45,45,45]),
    'S02': ({2: ('70/3','70/3')}, [50]*4),
    'S03': ({2: (0,0)}, [42,50,42,50]),
    'S04': ({3: (58,58)}, [50]*4),
    'S05': ({1: (35,35), 2: (26,26)}, [38,50,50,38]),
    'S06': ({1: (34,34)}, [50,55,50,55]),
    'S07': ({3: (36,36)}, [50]*4),
    'S08': ({1: ('33/4',11)}, [52,40,52,40]),
    'S09': ({2: ('721/16','1939/32')}, [50]*4),
    'S10': ({4: (37,37)}, [44,50,50,44]),
}


def check_endpoints(saved, files, cases):
    paper, rates = ENDPOINTS[saved['desk_id']]
    p, c = (e['expect'] for e in saved['events'])
    assert p['apply'] and c['apply'] == (rates != [50]*4)
    for i, ((key, f), h) in enumerate(zip(files.items(), cases), 1):
        def check(row, limits, percent):
            for name, raw in limits.items():
                x = F(raw)
                n, d = x.numerator, x.denominator
                area_key = 'true_clear_decimals' if name == 'true' else name + '_decimals'
                assert row[area_key] == float(round(x, 2))
                blocks, _ = divmod(n*f['price_per_decimal']*percent, 100000*d)
                assert row[name+'_limit'] == blocks*1000
                if name == 'low':
                    assert row['safe_amount'] == min(blocks*1000, f['requested'])
        low, high, actual = h['bounds']
        check(saved['files'][key], dict(low=low, high=high, true=actual), 50)
        a, b = paper.get(i, (low, high))
        check(p['files'][key], dict(low=a, high=b), 50)
        check(c['files'][key], dict(low=low, high=high), rates[i-1])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pack', type=Path, default=ROOT.parent/'Data Pack.zip')
    parser.add_argument('--write', action='store_true')
    parser.add_argument('desks', nargs='*')
    args = parser.parse_args()
    if not __debug__:
        raise RuntimeError('Run without -O; checks use assertions')
    practice(args.pack)
    folder = ROOT/'oracle'
    for path in ([folder/(name+'.py') for name in args.desks] or sorted(folder.glob('S??.py'))):
        evaluate(path, args.write)
