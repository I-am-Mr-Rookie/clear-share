"""Recompute the sealed desk. Pass --write to materialize its truth.json."""
import argparse, json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
DESK=Path(__file__).stem
FOLDER=Path(__file__).resolve().parents[1]/('desk_'+DESK)
def old(a,g,k,r): return F(240*a+12*g+3*k+r,3840)
def sajeda(area,gift,sale): return area*F(7,8)*F(1,4) + (19 if gift else 0) - (4 if sale else 0)
def dipali(area,same): return 32 if same else 0
def rayhan(area): return area
def imran(area,nigar,niloy): return 13 + (24 if nigar else 0) + (24 if niloy else 0)
CASES={
'T101':dict(land=sajeda,actual=(True,False),hand=('623/32','495/32','1231/32','1103/32'),claims=['Was the 19-decimal gift from Fahmida Hossain to Sajeda Akter signed and registered in 2022?','Does Sajeda Akter’s 4-decimal 2019 registered transfer describe this Chandipur school tract?'],limits=(0,0,0),history='Munir sold 23 to the school before death. Of 89 left, widow Shamsun took one eighth and Jahangir, Sajeda and Fahmida divided the balance 2:1:1. Fahmida gave Sajeda 19 in 2022, but the gift’s source is her own copy and remains open. Sajeda’s 2019 deed is registered, but its vague description may or may not be this school tract; in truth it is not. No restraints followed.',reasons={1:'The registry copy records Munir’s 23-decimal sale to the school.',2:'The family ledger is a government record of death and survivors.',3:'The gift copy was supplied by Fahmida, whose family gains from its effect.',4:'Rashedul has no stake and saw the family after the death.',5:'The registry records a 4-decimal sale but does not establish which land its vague description covers.',6:'Fahmida’s message is her own account of the gift, not an office record.'},tags='widow-inheritance-vague-schedule-gift-personal-copy-family-gain',formula='After the school sale, Sajeda inherits 89×7/8×1/4; add 19 if Fahmida’s gift is true and subtract 4 if the vague 2019 sale is this tract.'),
'T102':dict(land=dipali,actual=(True,),hand=(0,32),claims=['Is the SA 318 parcel in Gopal’s 2007 registered sale the same ground as RS 318 now offered by Dipali?'],limits=(0,0,0),history='Gopal registered a sale of 32 to Dipali on 19 Bhadra 1407. The 2008 survey renumbered the parcel without splitting it. Neither initial search covered that original sale; the renumbering is confirmed by the survey clerk but the office paper itself is not a certified map.',reasons={7:'The registered sale office record identifies SA 318 and 32 decimals.',8:'The survey office note states the old and new number kept the same boundary.',10:'The retired survey clerk says no second piece was created.',11:'The registry search did not inspect the damaged 2007 SA bundle.'},tags='survey-renumbering missing-year same-boundary office-scope',formula='Dipali owns 32 only if the old SA 318 and current RS 318 are the same parcel.'),
'T103':dict(land=rayhan,actual=(),hand=(79,),claims=[],limits=(0,0,0),history='Rayhan held 79 throughout. The registered agreement with Zainab never led to a transfer; her advance was returned. The separate machinery loan had no land charge and the registry search found no deed or mortgage.',reasons={12:'The agreement explicitly says it is not a registered deed and records the returned advance.',13:'Padmapar Finance says its closure letter concerns equipment, not land security.',14:'Rayhan’s own statement is consistent with the agreement and loan letter.',15:'The registry search is an office record finding no registered transfer or mortgage for these names and plot.'},tags='agreement-not-deed-machinery-loan-negative-search',formula='79 decimals remain clear: an agreement to sell and an equipment loan do not move or encumber land.'),
'T104':dict(land=imran,actual=(True,False),hand=(13,37,37,61),claims=['Did Nigar Begum’s later 43-decimal registered sale pass her remaining 24 decimals to Imran Hossain?','Did Niloy Hossain sign and register the 24 decimals in that same 43-decimal sale to Imran Hossain?'],limits=(0,0,0),history='Nigar held 51 and Niloy 24. Nigar first sold 27 to Sayeed in Ashar. Her later registered deed purported to sell 43 to Imran; it passed only her remaining 24 because she no longer owned the first 27. Niloy never executed the supposed second leaf, so Imran held 37 without encumbrance.',reasons={17:'Nigar’s photocopy states separate sale lines and dates but is not itself an office record.',18:'The registry certifies the earlier 27-decimal sale to Sayeed, which caps Nigar’s later line.',19:'Niloy denies signing and says he did not sell his 24.',20:'The market committee witness independently heard Niloy deny the second leaf.',21:'The rebinding notice leaves the Srabon book unavailable; it settles neither vendor’s later instrument.'},tags='oversale-separate-claims-opposite-accounts-missing-book',formula='Imran starts with 13; add min(24,51−27)=24 if Nigar’s later line is true and add 24 if Niloy’s separate line is true.')}
# Fill known limits exactly after loading prices.
def main():
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');o=p.parse_args()
 desk=json.loads((FOLDER/'desk.json').read_text(encoding='utf8')); assert desk['desk_id']==DESK
 docs={d['doc_id']:d for d in desk['documents']}; assert len(docs)==len(desk['documents'])
 for d in docs.values():
  if d['photo']: assert (FOLDER/d['photo']).is_file()
 out={}
 for f in desk['files']:
  c=CASES[f['file_id']]; area=F(str(f['area_decimals'])); vals={bits:c['land'](area,*bits) for bits in product((False,True),repeat=len(c['claims']))}; assert tuple(vals.values())==tuple(map(F,c['hand']))
  low,high=min(vals.values()),max(vals.values()); true=vals[c['actual']]; price=f['price_per_decimal']; lim=lambda x:(x*price//2000)*1000
  assert all(0<=x<=area and F(100*x).denominator!=2 for x in vals.values())
  reasons=[]
  for n,why in c['reasons'].items():
   did=f'{DESK}-{n:02d}'; assert docs[did]['file_id']==f['file_id']; reasons.append(f'{did}: {why}')
  worlds='; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed')+'='+str(x) for bits,x in vals.items())
  disp=lambda x:int(100*x+F(1,2))/100
  out[f['file_id']]=dict(true_history=c['history'],true_clear_decimals=disp(true),true_limit=lim(true),low_decimals=disp(low),high_decimals=disp(high),low_limit=lim(low),high_limit=lim(high),safe_amount=min(lim(low),f['requested']),open_claims=c['claims'],settled_by=reasons,traps=c['tags'].split(),derivation=c['formula']+' Exact clear decimals (claims in order): '+worlds+f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {f["requested"]}.')
 result={'desk_id':DESK,'files':out,'events':[]}; path=FOLDER/'truth.json'
 if o.write:path.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 if json.loads(path.read_text(encoding='utf8'))!=result: raise SystemExit(f'{path} differs from recomputed answers')
 print(f'{DESK}: {len(out)} histories agree')
if __name__=='__main__':main()
