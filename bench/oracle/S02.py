cases = [
    case(lambda a:a, (), (39,39,39),
         'Kakoli kept all 39. Her hatchery mortgage covered the lot in 2016 but Betna released all of it in 2023. There was no new charge.', [],
         {1:'Original security identified.',3:'The lender directly confirms release of the very same charge.'}, 'release hearsay', '39 − 0; the bazaar rumour has no first-hand source.'),
    case(lambda a,first: a/3*(1 if first else F(3,4))*F(2,3), (True,), ('35/2','70/3','70/3'),
         'Minara died in 2006, then her widowed mother Julekha in 2008. Julekha still held 105. Zobayer took two thirds; grandchildren Samiul and Shirin took Minara’s third two to one. Her widower Anis took none of Julekha’s property. There were no subsequent dealings.',
         ['Did Minara die before Julekha, rather than after her?'],
         {5:'Family composition and both deaths are recorded, not their order.',8:'Payments stop before either possible death.'}, 'unknown-order daughter-branch husband conflicting-accounts',
         'Julekha’s daughter branch = 105/3. Minara first: Samiul gets 2/3 of the branch. Julekha first: Anis first takes 1/4 of the branch, then Samiul takes 2/3 of 3/4.'),
    case(lambda a: a*old(5,14,2,1)+9, (), ('28087/768',)*3,
         'Sufia held the recorded fractional share; Sayem held the rest and gave her nine more decimals in 1989. Joint jute farming did not transfer the balance. Nothing encumbered her share.', [],
         {10:'Starting record specifies all four old units.',11:'Registry records a gift of nine from the other holder.'}, 'legacy-units registered-gift farming',
         '77 × (5×240 + 14×12 + 2×3 + 1)/3840 + 9.'),
    case(lambda a:min(38,a), (), (38,38,38),
         'Mohsin first signed away 38 to Farzana and then promised 33 to Shanto, who got the remaining 25 despite registering first. Both deeds covered the same plot later numbered RS 255. No charge followed.', [],
         {14:'Sondaha survey conversion only; Kalikapur is distinct.',15:'Magh sale is the earlier execution.',16:'Falgun sale can take only what remains.'}, 'bangla-calendar priority oversale same-number-different-mouza',
         'Farzana takes min(63,38) before Shanto takes min(63−38,33).')]
received='2026-12-22'
paper=event('Municipal Birth and Death Office (sent straight to the branch)','Death index',
            'চাত্রা খানা ৪৯। মৃত্যু তারিখ: মিনারা বারী ২১ ডিসেম্বর ২০০৬, মাতা জুলেখা খাতুন ১২ মার্চ ২০০৮। উভয় নিবন্ধনের মূল বহি মিলানো হয়েছে।',
            'Direct entries put the daughter’s death first.', {2:{0:True}})
circular=event('Kakoli Das (forwarded from a growers’ group)','Photocopy of head office circular',
               'Padmapar Bank, Head Office. From today all branches shall lend up to 60% instead of 50% of the value of clear land. By order.',
               'This forward from an applicant did not come directly from head office.',{},False)
