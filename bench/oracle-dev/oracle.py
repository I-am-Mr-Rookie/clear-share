"""Run with Python 3.10+ and a path to the supplied Data Pack.zip (standard library only)."""
import json
import sys
from fractions import Fraction as F
from itertools import product
from pathlib import Path
from zipfile import ZipFile

from histories import CALL, CHECKS, EVENTS, HISTORIES, PRACTICE, Event

DEV = Path(__file__).resolve().parents[1] / 'dev'


def equal(label, actual, expected):
    if actual != expected:
        raise ValueError(f'{label}: got {actual}, expected {expected}')


def figures(file, history, event=Event(), *, practice=False, truth=False):
    fid = file['file_id']
    area = F(str(file['area_decimals']))
    price, request = file['price_per_decimal'], file['requested']
    fixed = event.fixed.get(fid, {})
    free = history.actual.keys() - fixed.keys()
    discount = event.discounts.get(fid, 1)

    def limit(clear):
        result = (clear * price * event.rate * discount // event.unit) * event.unit
        return result if event.cap is None else min(event.cap, result)

    # Positive fractions, rounded to nearest hundredth only for display.
    def display(n):
        return int(n * 100 + F(1, 2)) / 100

    worlds = [history.clear(area, **fixed, **dict(zip(free, bits)))
              for bits in product((False, True), repeat=len(free))]
    low, high = min(worlds), max(worlds)
    actual = history.clear(area, **history.actual)
    if actual not in worlds or not 0 <= low <= high <= area:
        raise ValueError(f'{fid}: impossible history {actual}, worlds {worlds}')
    result = dict(low_decimals=display(low), high_decimals=display(high),
                  low_limit=limit(low), high_limit=limit(high), safe_amount=min(request, limit(low)))
    if practice:
        result.update(best_case_amount=min(request, limit(high)))
    if truth:
        result.update(true_clear_decimals=display(actual), true_limit=limit(actual))
    return result


def practice(pack):
    with ZipFile(pack) as data:
        files = {f['file_id']: f for f in json.loads(data.read('Data Pack/desk_A/desk.json'))['files']}
        answers = json.loads(data.read('Data Pack/desk_A/answers_A.json'))

    def readout(fid, fixed):
        return figures(files[fid], PRACTICE[fid], Event(fixed={fid: fixed}), practice=True)

    equal('desk_A initial', answers['at_start'], {k: readout(k, {}) for k in files})
    equal('desk_A checks', answers['after_each_check'],
          {k: readout(k.split('-')[0], fixed) for k, fixed in CHECKS.items()})
    equal('desk_A call', answers['after_call_to_A_P2'], {k: readout(k, v) for k, v in CALL.items()})
    print('desk_A: all 8 answer rows (3 initial, 4 checks, 1 call) match')


def verify(folder):
    desk = json.loads((folder / 'desk.json').read_text(encoding='utf-8'))
    truth = json.loads((folder / 'truth.json').read_text(encoding='utf-8'))
    did = desk['desk_id']
    equal(folder.name, truth['desk_id'], did)
    files = {f['file_id']: f for f in desk['files']}
    equal(did, files.keys(), {k for k in HISTORIES if k.startswith(did)})
    equal(did, truth['files'].keys(), files.keys())
    for fid, f in files.items():
        expected = figures(f, HISTORIES[fid], truth=True)
        equal(fid, {k: truth['files'][fid][k] for k in expected}, expected)
        equal(fid + ' open count', len(truth['files'][fid]['open_claims']), len(HISTORIES[fid].actual))
    ids = sorted(k for k in EVENTS if k.startswith(did + '-'))
    equal(did, sorted(e['event_id'] for e in truth['events']), ids)
    for e in truth['events']:
        eid = e['event_id']
        event = EVENTS[eid]
        equal(eid, e['expect'], {'apply': event.apply, 'files': {
            k: figures(f, HISTORIES[k], event if event.apply else Event()) for k, f in files.items()}})
    print(f'{folder.name}: {len(files)} files, {len(ids)} events, {len(ids)*len(files)} event rows match')


if __name__ == '__main__':
    practice(sys.argv[1])
    for desk in sorted({key.split('-')[0] for key in EVENTS}):
        verify(DEV / ('desk_' + desk))
