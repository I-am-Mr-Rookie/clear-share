"""Standalone sealed T2 oracle."""
import argparse,json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

def case(land,actual,bounds,history,claims,settled,tags,working): return dict(land=land,actual=tuple(actual),bounds=bounds,true_history=history,open_claims=claims,settled_by=settled,traps=tags.split(),derivation=working)
def run(program,cases):
 p=argparse.ArgumentParser();p.add_argument('--write',action='store_true');a=p.parse_args();program=Path(program).resolve();label=program.stem;folder=program.parent.parent/('desk_'+label);desk=json.loads((folder/'desk.json').read_text(encoding='utf8'));assert desk['desk_id']==label
 docs={d['doc_id']:d for d in desk['documents']};assert len(docs)==len(desk['documents'])
 out={}
 for f,c in zip(desk['files'],cases,strict=True):
  area,price,req=F(str(f['area_decimals'])),f['price_per_decimal'],f['requested'];assert len(c['actual'])==len(c['open_claims'])
  worlds={bits:c['land'](area,*bits) for bits in product((False,True),repeat=len(c['actual']))};low,high,actual=min(worlds.values()),max(worlds.values()),worlds[c['actual']];assert (low,high,actual)==tuple(map(F,c['bounds']))
  disp=lambda x:int(x*100+F(1,2))/100;lim=lambda x:(x*price//2000)*1000
  reasons=[]
  for n,r in c['settled_by'].items():
   did=f'{label}-{n:02}';assert docs[did]['file_id']==f['file_id'];reasons.append(f'{did}: {r}')
  vals='; '.join((''.join('Y' if b else 'N' for b in bits) or 'fixed')+'='+str(x) for bits,x in worlds.items())
  out[f['file_id']]=dict(true_history=c['true_history'],true_clear_decimals=disp(actual),true_limit=lim(actual),low_decimals=disp(low),high_decimals=disp(high),low_limit=lim(low),high_limit=lim(high),safe_amount=min(req,lim(low)),open_claims=c['open_claims'],settled_by=reasons,traps=c['traps'],derivation=c['derivation']+' Exact clear decimals (claims in order): '+vals+f'. Limit = 1000 × floor(clear × {price} / 2000); cap safe at {req}.')
 assert len(out)==4 and all(d['file_id'] in out for d in desk['people']+desk['documents'])
 assert all((folder/d['photo']).is_file() for d in desk['documents'] if d['photo'])
 expected=dict(desk_id=label,files=out,events=[]);path=folder/'truth.json'
 if a.write:path.write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
 assert json.loads(path.read_text(encoding='utf8'))==expected;print(label,len(out),'verified histories')

def sold_chain(a,second,over):
 return a-36-(min(28,a-36) if second else 0)-(min(40,a-36-min(28,a-36)) if over else 0)
def gap(a,found,old): return a-(17 if found else 0)-(12 if old else 0)
cases=[
 case(lambda a,sale,over:a-32- (min(29,a-32) if sale else 0) - (min(15,a-32-min(29,a-32)) if over else 0),(True,False),(0,21,0),'Bela Khatun held all 53. She registered a sale of 32 to Nayan in 2011, then a 29-decimal sale to Shaila in 2014; the second deed could pass only the remaining 21, leaving no land. A later paper promises another 15 but was never registered.', ['Did Bela register the 29-decimal sale to Shaila in 2014?','Did Bela register the later 15-decimal deed?'], {1:'Registry confirms the 32-decimal deed but not the later pages.',5:'Original deed register records 32 to Nayan.',9:'Borrower copy says 29 to Shaila but Sub-Registry search skipped 2014.',16:'Shaila’s copy is not a registered deed; the 15-decimal agreement is unregistered.'},'oversell-chain skipped-year unsigned-agreement','53 − 32 − (29 if claim) − (15 if claim), each sale capped by seller balance.'),
 case(gap,(True,False),(14,43,26),'Maksud Rahman bought 26 by registered deed in 2008 and later claimed another 17 from the same seller. A 2010 search checked only 2007 and 2009, so the second deed remains unresolved. A separate 12-decimal deed from 2006 is settled and lies outside this plot.', ['Was the 17-decimal deed registered in 2010?','Did the 12-decimal deed affect this plot?'], {2:'2008 registry deed establishes 26.',6:'The 2010 index response explicitly omitted 2010.',14:'The 2006 certified deed is for RS 998, not this RS 405.',10:'A first-hand account claims 17 in 2010.'},'search-gap-wrong-plot-overlap','43 − 17 if the 2010 deed exists; the 12-decimal deed is unrelated.'),
 case(lambda a,sale:a-21-(18 if sale else 0),(False,),(7,25,25),'Rasheda Begum held all 46 until a 21-decimal mortgage in 2017. A purported 18-decimal sale to Jony in 2022 appears in a borrower copy, but the registry search covers 2021 and 2023 only. The true sale was never registered.', ['Was the 18-decimal sale to Jony registered in 2022?'], {3:'Mortgage deed and release ledger settle 21 still charged.',7:'Search response says calendar 2022 was not searched.',11:'Jony supplied only a copy of the purported deed.'},'partial-search-gap-unregistered-sale','46 − 21 − (18 if claim).'),
 case(lambda a,first,second:a-24-(min(31,a-24) if first else 0)-(min(20,a-24-min(31,a-24)) if second else 0),(True,False),(0,32,1),'Sajid Hossain first registered 24 to Farhana in 2005 and then attempted to sell 31 to Masud in 2008; he retained only 1. A 2012 agreement says he sold a further 20, but it was never registered. The searches cover 2005 and 2008 but not 2012.', ['Was the 31-decimal sale to Masud registered in 2008?','Did Sajid register the 20-decimal 2012 sale?'], {4:'Registry certified 24 to Farhana.',12:'Registry certified 31 to Masud, capped by the seller’s remaining 32.',15:'The 2012 agreement is unregistered and only a copy.',17:'Search return covers 2005 and 2008, not 2012.'},'serial-oversale-seller-cap-search-gap','56 − 24 − min(31,32) − (20 if registered).')]
if __name__=='__main__':run(__file__,cases)
