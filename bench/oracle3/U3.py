import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]/'desk_U3'
def disp(x): return int(x*100+F(1,2))/100
def calc(d):
 fs={f['file_id']:f for f in d['files']}; ps={p['doc_id']:p for p in d['documents']}; out={}
 def c(k,fn,act,bounds,truth,claims,ev,tags,hist,der):
  f=fs[k]; a=F(str(f['area_decimals'])); w={b:fn(a,*b) for b in product((False,True),repeat=len(claims))}; assert (min(w.values()),max(w.values()),w[act])==tuple(map(F,bounds)),(k,w); lo,hi,real=(1000*(x*f['price_per_decimal']//2000) for x in (min(w.values()),max(w.values()),w[act])); assert (lo,hi,real,min(lo,f['requested']))==truth; src=[f'U3-{n:02}: {t}' for n,t in ev.items()]; assert all(ps[x.split(':')[0]]['file_id']==k for x in src); work='; '.join((''.join('Y' if z else 'N' for z in b) or 'fixed')+'='+str(x) for b,x in w.items()); out[k]=dict(true_history=hist,true_clear_decimals=disp(w[act]),true_limit=real,low_decimals=disp(min(w.values())),high_decimals=disp(max(w.values())),low_limit=lo,high_limit=hi,safe_amount=min(lo,f['requested']),open_claims=claims,settled_by=src,traps=tags.split(),derivation=der+' Exact clear decimals (claims in order): '+work+f'. Limit = 1000 × floor(clear × {f["price_per_decimal"]} / 2000); cap safe at {f["requested"]}.')
 c('U031',lambda a,r:a-(0 if r else 20-7),(False,),(49,62,49),(828000,1047000,828000,700000),['Did Usha Bank release all twenty mortgage decimals in 2022?'],{1:'Bank records the original twenty.',5:'Bank release entry records seven released and thirteen remaining; later volume is absent.',9:'Borrower claims full release.',13:'Former clerk claims full release but expects repayment from this loan.'},'mortgage-release interested-clerk missing-ledger','Mariam owned 62; after seven released, thirteen remain charged. A full release would remove all thirteen.','62 − (20 − 7) if full release claim is false; 62 if true.')
 c('U032',lambda a,d:a*F(2,3) if d else a,(True,),(56,84,56),(1022000,1533000,1022000,900000),['Did Habib leave a living daughter, Rowshon, when he died?'],{2:'Official register establishes death, widowhood and the son but has damaged daughter pages.',6:'Borrower copy asserts only son and gains from exclusion.',10:'Neighbour says she knew a living daughter and gains nothing.',14:'Rowshon identifies herself and benefits from her share.'},'inheritance-damaged-register-Bangla','With daughter, son owns 2/3 × 84 = 56; without daughter, all 84.','84 × 2/3 when daughter exists.')
 c('U033',lambda a,r:a-6-(0 if r else 14),(False,),(31,45,31),(638000,927000,638000,638000),['Did Uday Bank release the eastern 14 decimals?'],{3:'Bank ledger records the eastern 14 mortgage.',7:'Court directly records six separate northern restrained decimals.',11:'Borrower reports seeing the release stamp and supplies a photocopy.',15:'Court assistant independently confirms six remain restrained and separate.'},'mortgage-release-court-disjoint','Rina owns 51; six are court-barred and a separate fourteen remain mortgaged.','51 − 6 − 14 if live; 51 − 6 if released.')
 c('U034',lambda a:a*F(29,70),(),(29,29,29),(419000,419000,419000,419000),[],{4:'Registry records registered sale of 29.',8:'Official index covers RS 909 and the relevant years.',12:'Deed writer witnessed the sale without gain.'},'registered-sale-index-fixed','Jalal registered 29 to Sabbir; the index finds no other conveyance or mortgage.','min(70,29).')
 return {'desk_id':'U3','files':out,'events':[]}
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');a=p.parse_args();r=calc(json.loads((ROOT/'desk.json').read_text(encoding='utf8')));t=ROOT/'truth.json';
 if a.write:t.write_text(json.dumps(r,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 if r!=json.loads(t.read_text(encoding='utf8')):raise SystemExit('U3 truth differs')
 print('U3: 4 histories agree')
