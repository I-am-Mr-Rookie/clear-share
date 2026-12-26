cases = [
    case(lambda a,son:a/(3+2*son), (True,), ('89/5','89/3','89/5'),
         'Morjina died widowed in 2019, still holding 89. Sons Zahid and Nayeem and daughter Israt all survived. Nayeem was born during the missing years. Each son got two fifths and Israt one fifth, free of other claims.',
         ['Was Nayeem a second surviving son of Morjina?'],
         {1:'Death and widowhood.',2:'Two known children; part of the register is missing.',3:'Certificate only repeats Israt, who benefits from excluding Nayeem.',5:'Another report of Maliha is not a second witness.'}, 'borrower-sourced-certificate missing-register repeated-source',
         'Daughter weight 1 of 2+1 plus 2 if the other son exists: 89/(3+2s).'),
    case(lambda a:0, (), (0,0,0),
         'Manik owned all 53 until his gift signed 9 August 2005. Sunil’s purported sale to Ratan was signed five days before Sunil owned anything. It passed nothing and the later gift never cured it. No further conveyance was made.', [],
         {6:'Seller signed on 4 August; his recital of ownership is not established by registration.',7:'He acquired title only on 9 August.',10:'Index rules out any other registered transfer.'}, 'after-acquired-title execution-date recital tax',
         'min(26,0) when signed; September registration does not change the date.'),
    case(lambda a,released:a-16-7-(0 if released else 23), (True,), (35,58,58),
         'Jannat retained title to all 81. Aduri released its western 23 in 2022. Chitra still holds the eastern 16 and a live court order blocks seven separate central decimals. The copied release is genuine.',
         ['Was the western mortgage K-710 discharged in April 2022?'],
         {11:'Aduri records the original mortgage but gives no current status.',12:'Eastern 16 still charged.',13:'The injunction affects seven separate decimals.'}, 'copy same-source disjoint-charges court',
         '81 − 16 − 7 − 23 if K-710 persists; the copy and message count only as Jannat.'),
    case(lambda a:min(22,a), (), (22,22,22),
         'Mahjabin sold 22 to Parvez by a registered deed in June 2019. He retained it free of charges and she kept the balance.', [],
         {17:'Registered sale, exact land and parties.'}, 'clean-sale', 'min(49,22).')]
received='2026-12-07'
paper=event('Aduri Bank (sent straight to the branch)','Redemption ledger',
            'Mandari RS 957, Jannat Ferdous. Release book 4 p. 62: K-710, mortgage 5113, western 23 decimals discharged without reservation on 10 April 2022.',
            'The lender now supplies its own release entry. Neither the court restraint nor Chitra’s charge is affected.',{3:{0:True}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Rate advice',
               'For Mandari, cut the present lending percentage by ten percent with immediate effect. Use the reduced rate for this week.',
               'A relative ten percent cut gives 45%, but ten percentage points gives 40%. Amounts would differ, so no change pending clarification.',{},False)
