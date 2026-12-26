import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path
def case(land,actual,bounds,hist,claims,settled,tags,der): return dict(land=land,actual=actual,bounds=tuple(map(F,bounds)),true_history=hist,open_claims=claims,settled_by=settled,traps=tags.split(),derivation=der)
cases=[
case(lambda a,d:(a-8)*F(2,3) if d else a-8,(True,),(36,54,36),'Jalal sold 8, died widowed, and his son Imran inherited the balance. A daughter Saira also survived him and therefore shares the residue; her husband takes nothing. No charge exists.', ['Was Saira a living daughter of Jalal when he died?'], {1:'Registered sale deed covers 8.',2:'Death ledger records widower status and Imran.',3:'Ruma claims firsthand knowledge of Saira; no gain.',4:'Repeated note has the same source and adds no witness.'},'death-daughter-open repeated-source','(62−8)×(2/3 if daughter else 1).'),
case(lambda a,r:a-9-(0 if r else 14),(False,),(25,39,31),'Koli held 48. Only 6 of the southern 14 mortgaged decimals were released, so 8 stay mortgaged; a separate western 9 court restraint remains live. One cashier cannot settle this.', ['How much of the southern 14-decimal mortgage was released: all 14, only 6, or none?'], {5:'Registered mortgage covers southern 14.',6:'Court order covers western 9.',7:'Koli supplies the all-release copy.',8:'Cashier has firsthand ledger knowledge and no gain.'},'mortgage-partial-release-court-disjoint','48−9−14 if nothing was released; 48−9 if all was released; the true history is 48−9−8.'),
case(lambda a:a-8,(),(42,42,42),'Tania held 31, received a registered 19-decimal gift from Mina, then registered an 8-decimal sale. The balance is unencumbered.',[],{9:'Registered gift deed.',11:'Registered sale deed.'},'registered-gift-sale-clean','31+19−8 on a plot of 50.'),
case(lambda a,x,y:12*x+9*y,(True,True),(0,21,21),'Murad began with no land. Rafiq registered 12 to him and Sami registered 9 to him; each sale was witnessed. The second witness has a debt interest, so both deeds remain open claims.', ['Did Rafiq register the 12-decimal sale to Murad?','Did Sami register the 9-decimal sale to Murad?'], {13:'Borrower photocopy states Rafiq sale.',14:'Borrower photocopy states Sami sale.',15:'Mokbul witnessed Rafiq without gain.',16:'Shila witnessed Sami but gains through her brother.'},'two-sales-independent-gain','12 if Rafiq deed holds plus 9 if Sami deed holds.') ]

def disp(x): return int(x*100+F(1,2))/100
def main():
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');a=p.parse_args(); pr=Path(__file__).resolve(); fol=pr.parent.parent/('desk_'+pr.stem); desk=json.loads((fol/'desk.json').read_text(encoding='utf8')); docs={x['doc_id'] for x in desk['documents']}; assert len(docs)==len(desk['documents']); assert all((fol/x['photo']).is_file() for x in desk['documents'] if x['photo']); ids=[f'U{int(pr.stem[1:]):02}{i}' for i in range(1,5)]; fs={x['file_id']:x for x in desk['files']}; assert set(fs)==set(ids); assert all(x['file_id'] in fs for x in desk['documents']+desk['people']); out=fol/'truth.json'; roots={}
 for key,r in zip(ids,cases):
  f=fs[key]; area=F(str(f['area_decimals'])); w={bits:r['land'](area,*bits) for bits in product((False,True),repeat=len(r['open_claims']))}; lo,hi=min(w.values()),max(w.values()); actual=F(31) if key=='U072' else w[r['actual']]; assert (lo,hi,actual)==r['bounds'] and all(F(100*x).denominator!=2 for x in w.values()); lim=lambda x:1000*(x*f['price_per_decimal']//2000); trace=[]
  for no,why in r['settled_by'].items(): assert f'{pr.stem}-{no:02}' in docs; trace.append(f'{pr.stem}-{no:02}: {why}')
  exact='; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed')+'='+str(x) for bits,x in w.items()); roots[key]=dict(true_history=r['true_history'],true_clear_decimals=disp(actual),true_limit=lim(actual),low_decimals=disp(lo),high_decimals=disp(hi),low_limit=lim(lo),high_limit=lim(hi),safe_amount=min(f['requested'],lim(lo)),open_claims=r['open_claims'],settled_by=trace,traps=r['traps'],derivation=r['derivation']+' Exact clear decimals: '+exact+f'. Limit=1000 × floor(clear × {f["price_per_decimal"]}/2000); cap safe at {f["requested"]}.')
  # true history of U072 is a partial release, which lies between the two extremes
 expected={'desk_id':pr.stem,'files':roots,'events':[]}
 if a.write: out.write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 assert json.loads(out.read_text(encoding='utf8'))==expected; print(pr.stem,'4 files agree')
if __name__=='__main__': main()
