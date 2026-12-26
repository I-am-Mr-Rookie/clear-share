"""Compute T6 sealed truth."""
import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
D='T6'; FOLDER=Path(__file__).resolve().parents[1]/'desk_T6'
def shown(x): return int(x*100+F(1,2))/100
def make(f, docs, fn, actual, questions, history, evidence, tags, derivation):
 a=F(str(f['area_decimals'])); worlds={b:fn(a,*b) for b in product((False,True),repeat=len(questions))}; lo,hi= min(worlds.values()),max(worlds.values()); truth=worlds[actual]; p=f['price_per_decimal']; lim=lambda x:(x*p//2000)*1000
 assert all(0<=x<=a for x in worlds.values()); assert all(docs[f'T6-{i:02}']['file_id']==f['file_id'] for i in evidence)
 out=dict(true_history=history,true_clear_decimals=shown(truth),true_limit=lim(truth),low_decimals=shown(lo),high_decimals=shown(hi),low_limit=lim(lo),high_limit=lim(hi),safe_amount=min(f['requested'],lim(lo)),open_claims=questions,settled_by=[f'T6-{i:02}: {r}' for i,r in evidence.items()],traps=tags.split(),derivation=derivation+' Exact clear decimals: '+ '; '.join((''.join('Y' if z else 'N' for z in b) or 'fixed')+'='+str(x) for b,x in worlds.items())+f'. Limit = 1000 × floor(clear × {p} / 2000); cap safe at {f["requested"]}.')
 return out
def compute():
 desk=json.loads((FOLDER/'desk.json').read_text(encoding='utf8')); files={f['file_id']:f for f in desk['files']}; docs={d['doc_id']:d for d in desk['documents']}; assert desk['desk_id']==D and len(files)==4
 r={}
 r['T061']=make(files['T061'],docs,lambda a,wife:a*(F(7,8) if wife else 1)*F(2,3),(True,),['Was Pabel Chowdhury\'s mother living as the deceased\'s wife on the date of death?'],'Rahim Chowdhury died owning all 88. His widow Shahana, son Pabel and daughter Rupa survived. Pabel is the borrower and no conveyance followed.',{1:'Death register confirms Rahim and plot.',2:'Household register names Pabel and Rupa, but its marriage pages are incomplete.',3:'The neighbour personally knew Shahana at Rahim’s death and has no family or loan interest.',4:'Pabel’s own statement is interested and is not an independent answer.'},'inheritance spouse-open borrower-interest','88 × (7/8 if wife survives) × 2/3.')
 r['T062']=make(files['T062'],docs,lambda a,release:a-18+8*release,(True,),['Did Meghna Bank release the eastern eight of the 18-decimal mortgage in 2024?'],'Mita Sen owned 62 and mortgaged the eastern 18 to Meghna Bank in 2021. A release of eight was actually entered in 2024, leaving ten charged.',{5:'Registry records establish Mita’s purchase and 18-decimal mortgage.',6:'The bank letter supplied by borrower is only a copy and names no release page.',7:'Mita personally says eight were released; her loan benefits, so she gains.',8:'A disinterested former bank clerk personally entered the release, but no office reply confirms the current ledger.',9:'The survey assistant saw the eastern strip and says ten markers remain; this does not establish a discharge.'},'mortgage-release interested-witness copy-map','62 − 18 + 8 if release happened.')
 r['T063']=make(files['T063'],docs,lambda a,registered:14+22*registered-9,(True,),['Was sale deed 441/2018 from Karim Uddin to Joya Rahman registered?'],'Joya Rahman began with 14. Karim Uddin held 30 and signed a purported 22-decimal sale to Joya in 2018. Joya sold nine onward in 2020; if the earlier sale was not registered, that later deed passed nothing.',{10:'The 2020 registered sale to Rasheda is recorded by the registry.',11:'The borrower’s copy claims registration but its recital is not settled by the copy itself.',12:'The registry clerk saw Karim and Joya complete the 2018 registration.',13:'A second unrelated witness saw the same registration.',14:'The search-office response did not cover the 2018 volume and therefore leaves the claim open.'},'registered-deed two-witness later-sale-cap','14 + 22 if the 2018 sale was registered, then subtract nine.')
 r['T064']=make(files['T064'],docs,lambda a:a-12,(),[],'Foysal Ahmed owned all 59. A current court order restrains 12 northern decimals from transfer or mortgage; the balance is free. No other conveyance or charge exists.',{15:'Certified court order names the plot and restrains exactly 12.',16:'Current status certificate says the order remains in force and no other restraint exists.',17:'Field measurement places the 12 restrained decimals wholly inside this plot.',18:'Tax receipt does not move ownership or override the court order.'},'court-restraint clean-balance','59 − 12.')
 return {'desk_id':D,'files':r,'events':[]}
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');a=p.parse_args(); e=compute(); t=FOLDER/'truth.json'
 if a.write:t.write_text(json.dumps(e,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 elif json.loads(t.read_text(encoding='utf8'))!=e:raise SystemExit(f'{t} differs')
 print(D,'4 files', 'written' if a.write else 'verified')
