import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]/'desk_U4'
def old(a,g=0,k=0,r=0):return F(((a*20+g)*4+k)*3+r,3840)
def disp(x):return int(x*100+F(1,2))/100
def calc(d):
 fs={f['file_id']:f for f in d['files']};ps={p['doc_id']:p for p in d['documents']};o={}
 def c(k,fn,act,bounds,truth,claims,ev,tags,hist,der):
  f=fs[k];a=F(str(f['area_decimals']));w={b:fn(a,*b) for b in product((False,True),repeat=len(claims))};assert(min(w.values()),max(w.values()),w[act])==tuple(map(F,bounds)),(k,w);lo,hi,re=(1000*(x*f['price_per_decimal']//2000) for x in(min(w.values()),max(w.values()),w[act]));assert (lo,hi,re,min(lo,f['requested']))==truth;src=[f'U4-{n:02}: {t}' for n,t in ev.items()];assert all(ps[x.split(':')[0]]['file_id']==k for x in src);ww='; '.join((''.join('Y' if z else 'N' for z in b)or'fixed')+'='+str(x) for b,x in w.items());o[k]=dict(true_history=hist,true_clear_decimals=disp(w[act]),true_limit=re,low_decimals=disp(min(w.values())),high_decimals=disp(max(w.values())),low_limit=lo,high_limit=hi,safe_amount=min(lo,f['requested']),open_claims=claims,settled_by=src,traps=tags.split(),derivation=der+' Exact clear decimals (claims in order): '+ww+f'. Limit = 1000 × floor(clear × {f["price_per_decimal"]} / 2000); cap safe at {f["requested"]}.')
 c('U041',lambda a:a*F(18,92)+a*old(1,7),(),(F(2061,80),)*3,(387000,387000,387000,387000),[],{1:'Registered sale gives 18.',2:'Registered gift states 1 anna 7 ganda of whole SA/RS plot.',6:'Land office confirms SA 144 is RS 620.'},'old-anna-ganda-SA-RS','Lamia owns 18 + 92 × 27/320 = 2061/80 decimals.','18 + 92 × (1 anna 7 ganda)/16 anna.')
 c('U042',lambda a,d:a*F(2,3) if d else a,(True,),(F(136,3),68,F(136,3)),(786000,1179000,786000,700000),['Did Suresh leave a living daughter, Mita, at death?'],{3:'Official register proves death and son but damaged daughter pages.',7:'Borrower heir certificate benefits from excluding a sister.',11:'Neighbour says Mita lived and gains nothing.',13:'Mita identifies herself and claims a share.'},'Bangla-date-missing-register-heir','With a daughter, Tuhin takes 2/3 × 68 = 136/3; without, 68.','68 × 2/3 if daughter exists.')
 c('U043',lambda a,r:a-7-(0 if r else 16),(False,),(34,50,34),(676000,995000,676000,676000),['Did Nodi Bank release the western 16 decimals?'],{4:'Bank mortgage records western 16.',8:'Court office blocks a separate southern seven.',12:'Borrower reports seeing the release stamp and having a copy, not a direct bank letter.',14:'Bank old ledger covers through 1429 but later volume is unavailable.'},'mortgage-release-court-Bangla-calendar','Nusrat has 57; seven are court-barred and sixteen remain mortgage-blocked unless released.','57 − 7 − 16 if live; 57 − 7 if released.')
 c('U044',lambda a:a*F(27,64),(),(27,27,27),(440000,440000,440000,420000),[],{5:'Registry records registered sale of 27.',9:'Official SA/RS index search finds the deed and no other claim.',15:'Survey helper independently confirms identity and has no gain.'},'Bangla-calendar-SA-RS-clean-sale','Registered deed passes 27; official index confirms no other transfer or charge.','min(64,27).')
 return {'desk_id':'U4','files':o,'events':[]}
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');a=p.parse_args();r=calc(json.loads((ROOT/'desk.json').read_text(encoding='utf8')));t=ROOT/'truth.json'
 if a.write:t.write_text(json.dumps(r,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 if r!=json.loads(t.read_text(encoding='utf8')):raise SystemExit('U4 truth differs')
 print('U4: 4 histories agree')
