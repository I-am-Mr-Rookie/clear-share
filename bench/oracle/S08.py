cases = [
    case(lambda a,parent_first,sale:(a-33*sale)/3/4 if parent_first else 0, (True,True), (0,11,'33/4'),
         'Sirajul sold 33 to Morshed in 2002. He died widowed in 2010 before Tania, who died in 2011. Arif took 66 and Tania 33. Her husband Mizan then took 33/4, her son Sayan the rest. No charge attached. Anika confused two patients.',
         ['Did Sirajul die before Tania rather than after her?', 'Was the 33-decimal sale to Morshed registered in 2002?'],
         {1:'Both deaths and all heirs but no order.',5:'Registry has not searched the disputed volume.'}, 'two-deaths spouse-of-dead-child earlier-sale dependent-impact',
         'Estate = 132 − 33s. If Sirajul first: Mizan takes 1/4 of Tania’s 1/3. Otherwise Sayan represents her directly and Mizan gets 0. Mizan gains; Anika alone says Tania died first.'),
    case(lambda a:17+min(26,17), (), (34,34,34),
         'Shampa began with 17, Biplab with 26 and Debjani with 21. Biplab freely gave 17 of his own land to his sister by registered gift in 2016. Jesmin witnessed the transaction. Nothing thereafter diminished Shampa’s 34.', [],
         {7:'Biplab gives up his own land and is therefore not a gainer despite kinship.',8:'Jesmin independently saw signing and registration; nobody eligible contradicts.'}, 'donor-exception two-witnesses sibling', '17 + min(26,17); rule 11 allows the donor to corroborate.'),
    case(lambda a:a-(37+13-13), (), (64,64,64),
         'Mostafa owns all 101. The bank’s western 37 remains charged. The court restrained 13 lying entirely within that charge. There are no other restrictions.', [],
         {11:'Bank security covers the western 37.',12:'Court order identifies only an internal strip.',13:'Official boundaries confirm containment.'}, 'overlap mortgage court-order', '101 − (37 + 13 − 13) by union of the two blocked areas.'),
    case(lambda a:a, (), (38,38,38),
         'Faria owns all 38 free of any restraint. Tarannum requested an order, but none issued. The unrelated Bagmara parcel has the same survey number.', [],
         {16:'This is a request, not an order.',17:'Court confirms receipt but no order.'}, 'petition-only hearsay duplicate-plot', '38 − 0. A pending application does not block land.')]
received='2026-11-10'
paper=event('Union Parishad office (sent straight to the branch)','Certified death entries',
            'বাগমারা বহি ১৭১। সিরাজুল বারী, মৃত্যু ৪ মাঘ ১৪১৬। কন্যা তানিয়া বারী, মৃত্যু ১৯ ভাদ্র ১৪১৮। জন্ম ও মৃত্যু নিবন্ধন শাখা।',
            'The father died first. The separate earlier sale remains open.',{1:{0:True}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Regional lending table',
               'বসন্তপুর মৌজায় দায়মুক্ত জমির মূল্যের ৪০ শতাংশ আর বাগমারা মৌজায় ৫২ শতাংশ হারে সীমা গণনা হবে। নিচের পূর্ণ হাজারে নামানোর পর চাহিদার বেশি দেওয়া যাবে না।',
               'Two explicit mouza rates replace the ordinary percentage, with the usual cap.',{1:F(52,100),2:F(40,100),3:F(52,100),4:F(40,100)})
