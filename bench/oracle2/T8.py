"""Run with --write to materialize the answer key; omit it to check the saved key."""
import argparse, json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

def old(anna,ganda,kara,kranti): return F(((anna*20+ganda)*4+kara)*3+kranti,3840)
def case(land,actual,bounds,history,claims,settled,tags,working): return dict(land=land,actual=actual,bounds=tuple(map(F,bounds)),true_history=history,open_claims=claims,settled_by=settled,traps=tags.split(),derivation=working)

cases = [
 case(lambda a,daughter:(a-18-21)*F(2,3) if daughter else a-18-21, (False,), (F(68,3),34,34),
  'Firoz sold 18 to Dilara in 2003 and gave 21 to Bina in 2005, both by registered deeds. He died widowed in 2010. Arif inherited the remaining 34; a later claim that Firoz had another daughter is false. No charge or restraint exists.', ['Did Firoz leave a second daughter alive at his death?'],
  {1:'Registered sale deed 402/03.',2:'Registered gift deed 711/05.',3:'Death and sole-child entry.',5:'Sakina’s personal account opens a second-heir claim; it is not an office record.'}, 'registered-sale registered-gift sole-heir competing-heir',
  '73 − 18 − 21; if a daughter exists, Arif receives two thirds of the remainder.'),
 case(lambda a,mortgage:a*F(1,8)+5-6*mortgage, (False,), (F(45,4),F(69,4),F(69,4)),
  'Nashid died in 2018 leaving wife Momena, son Nayan and daughter Shaila. Momena took one eighth; Nayan took two thirds of the residue and later registered a gift of five of his own decimals to Momena. A neighbour’s alleged 6-decimal mortgage is false; Momena’s title is otherwise clear.', ['Did Momena mortgage six of her decimals to a moneylender in 2017?'],
  {6:'Death and family ledger records the wife and two children.',7:'Registered gift 901/19 records Nayan’s five-decimal gift.',8:'Nayan confirms only his own gift; the tax receipt is not used for title.',10:'Basir’s firsthand account opens the alleged mortgage claim.'}, 'inheritance-wife-son-daughter-private-mortgage',
  'Momena = 98/8 + 5 − 6 if the alleged mortgage is true.'),
 case(lambda a,released:a-12*(1-released), (True,), (28,40,40),
  'Panna began with 9 and received a registered 31-decimal gift from Jahura in 2007. Monai’s cooperative note says the 12-decimal security was released in 2019; Panna says the same. No other charge exists.', ['Was the cooperative’s 12-decimal security released in September 2019?'],
  {1:'Registered gift gives Panna 31.',2:'Monai says the security ledger shows release.',3:'Panna confirms payment and release but gains from it.',4:'The plot visit finds no new charge but is not proof of release.'}, 'released-security-person-claim',
  '40 − 12 if the release claim is false; 40 if true.'),
 case(lambda a,mortgage:a-27-24-8*mortgage, (False,), (29,37,37),
  'Nigar held 51, Niloy 24 and Imran 13. Nigar registered a sale of 27 to Sayeed, then a registered sale of her remaining 24 to Imran in 2022. Imran therefore has 37. A firsthand lender account alleging an 8-decimal mortgage is false.', ['Did Imran mortgage eight of his decimals to the lender in 2023?'],
  {1:'Registered sale 12/22 to Sayeed establishes 27 conveyed.',3:'Registered sale 66/22 establishes 24 conveyed to Imran.',4:'Sayeed confirms his registry return; the RS 229 scan is misfiled.',19:'The lender’s firsthand account opens the alleged mortgage claim.'}, 'two-sales-misfiled-adjacent-plot-private-mortgage',
  'Imran = 13 + 24 − 8 if the alleged mortgage is true.')]

def display(x): return int(x*100+F(1,2))/100

def solve(file,r,docs,desk_id):
 area=F(str(file['area_decimals'])); price=file['price_per_decimal']; request=file['requested']
 worlds={bits:r['land'](area,*bits) for bits in product((False,True),repeat=len(r['open_claims']))}
 low,high=min(worlds.values()),max(worlds.values()); actual=worlds[r['actual']]
 assert all(type(x) in (F,int) and F(100*x).denominator!=2 for x in worlds.values())
 assert 0<=low<=high<=area and (low,high,actual)==r['bounds'], file['file_id']
 limit=lambda x:1000*(x*price//2000)
 trace=[]
 for number,why in r['settled_by'].items():
  source=f'{desk_id}-{number:02}'; assert source in docs; trace.append(f'{source}: {why}')
 exact='; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed')+'='+str(x) for bits,x in worlds.items())
 return dict(true_history=r['true_history'],true_clear_decimals=display(actual),true_limit=limit(actual),low_decimals=display(low),high_decimals=display(high),low_limit=limit(low),high_limit=limit(high),safe_amount=min(request,limit(low)),open_claims=r['open_claims'],settled_by=trace,traps=r['traps'],derivation=r['derivation']+' Exact clear decimals (claims in order): '+exact+f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {request}.')

def main():
 p=argparse.ArgumentParser(); p.add_argument('--write',action='store_true'); a=p.parse_args(); prog=Path(__file__).resolve(); folder=prog.parent.parent/('desk_'+prog.stem); desk=json.loads((folder/'desk.json').read_text(encoding='utf8')); assert desk['desk_id']==prog.stem
 docs={d['doc_id'] for d in desk['documents']}; assert len(docs)==len(desk['documents']); assert all((folder/d['photo']).is_file() for d in desk['documents'] if d['photo'])
 ids=[f'T{int(prog.stem[1:]):02}{i}' for i in range(1,5)]; files={f['file_id']:f for f in desk['files']}; assert set(files)==set(ids); assert all(d['file_id'] in files for d in desk['documents']+desk['people'])
 roots={key:solve(files[key],r,docs,prog.stem) for key,r in zip(ids,cases,strict=True)}; expected={'desk_id':prog.stem,'files':roots,'events':[]}; out=folder/'truth.json'
 if a.write: out.write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 if json.loads(out.read_text(encoding='utf8'))!=expected: raise SystemExit(f'{out} differs')
 print(prog.stem,len(roots),'files agree')
if __name__=='__main__': main()
