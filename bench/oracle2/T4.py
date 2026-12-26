import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]/'desk_T4'
def old(a,g=0,k=0,r=0): return F(((a*20+g)*4+k)*3+r,3840)
def disp(x): return int(x*100+F(1,2))/100
def calc(desk):
 fs={f['file_id']:f for f in desk['files']}; ps={p['doc_id']:p for p in desk['documents']}; out={}
 def case(key,fn,actual,bounds,truth,claims,ev,traps,der):
  f=fs[key]; a=F(str(f['area_decimals'])); ws={b:fn(a,*b) for b in product((False,True),repeat=len(claims))}; assert (min(ws.values()),max(ws.values()),ws[actual])==tuple(map(F,bounds)),(key,ws)
  lo,hi,real=(1000*(x*f['price_per_decimal']//2000) for x in (min(ws.values()),max(ws.values()),ws[actual])); assert (lo,hi,real,min(lo,f['requested']))==truth
  src=[]
  for n,t in ev.items(): assert ps[f'T4-{n:02}']['file_id']==key; src.append(f'T4-{n:02}: {t}')
  work='; '.join((''.join('Y' if x else 'N' for x in b) or 'fixed')+'='+str(x) for b,x in ws.items())
  out[key]=dict(true_history=der[0],true_clear_decimals=disp(ws[actual]),true_limit=real,low_decimals=disp(min(ws.values())),high_decimals=disp(max(ws.values())),low_limit=lo,high_limit=hi,safe_amount=min(lo,f['requested']),open_claims=claims,settled_by=src,traps=traps.split(),derivation=der[1]+' Exact clear decimals (claims in order): '+work+f'. Limit = 1000 × floor(clear × {f["price_per_decimal"]} / 2000); cap safe at {f["requested"]}.')
 case('T041',lambda a:a*F(24,96)+a*old(2,5,0,0),(),(F(75,2),)*3,(555000,555000,555000,555000),[],{1:'Prior sale identifies 24 decimals.',2:'Registered gift gives 2 anna 5 ganda of the whole SA/RS plot.',4:'Survey office ties SA 238 to unchanged RS 714.'},'old-anna-ganda SA-RS fixed-sale','Farhana had 24 + 96 × (2 anna 5 ganda)/16 anna = 75/2 clear decimals.')
 case('T042',lambda a,daughter:a*F(2,3) if daughter else a,(True,),(48,72,48),(849000,1274000,849000,849000),['Did Abdul Latif leave a living daughter, Moyna, when he died?'],{3:'Official death and family register is incomplete for the damaged daughter pages.',5:'The certificate repeats the borrower’s claim and does not investigate daughters.',9:'Jharna says she knew Moyna and attended the funeral, without gaining from the loan.',13:'Sohag denies knowing a sister and benefits from exclusion.',16:'Moyna says firsthand that she was alive and has children, but benefits from land.'},'Bangla-date missing-page heir-claim repeated-source','With a daughter, son takes 2/3 × 72 = 48; without one he takes all 72.')
 case('T043',lambda a,released:a-5-(0 if released else 18),(False,),(22,40,22),(486000,884000,486000,486000),['Did Uday Bank release the western 18 decimals under mortgage 19/2018?'],{6:'Uday Bank’s registered deed records the western 18-decimal mortgage.',10:'Court order blocks a separate northern five decimals.',12:'Borrower repeats a bank employee’s statement but has no release record.',15:'The bank ledger records no release seal or signature after the mortgage.',},'old-ledger mortgage-release court-overlap','Clear = 45 − court 5 − mortgage 18 if still live; release would restore those 18.')
 case('T044',lambda a:a*F(26,60),(),(26,26,26),(412000,412000,412000,412000),[],{7:'Registry deed 770/1406 identifies 26 decimals from Nurul to Kabir in SA 112 and RS 330.',11:'Independent survey helper confirms old/new survey identity.',14:'Official index search confirms that deed and finds no other conveyance or charge.'},'Bangla-calendar SA-RS index clean-sale','Registered deed passes 26 decimals; the official index confirms no later claim or charge.')
 assert set(out)==set(fs); return {'desk_id':'T4','files':out,'events':[]}
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true'); a=p.parse_args(); r=calc(json.loads((ROOT/'desk.json').read_text(encoding='utf8'))); t=ROOT/'truth.json'
 if a.write:t.write_text(json.dumps(r,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 if r!=json.loads(t.read_text(encoding='utf8')): raise SystemExit('T4: truth differs')
 print('T4: 4 histories agree')
