cases = [
    case(lambda a,m:a-14*m, (False,), (21,35,35),
         'Jewel has owned all 35 throughout. No mortgage was ever given; Dola mixed up two borrowers. The initial negative search was for another plot.',
         ['Was there a mortgage of the southern 14 in favour of Nodi Bank in 2020?'],
         {2:'Registry searched RS 508, not RS 580.',4:'Land office identifies the actual holding.'}, 'plot-transposition single-witness mortgage', '35 − 14 if charged. Dola alone reports execution.'),
    case(lambda a,r:a-(0 if r else 32), (False,), (26,58,26),
         'Samina holds all 58. Her 2020 mortgage of 32 to Nodi remains in force. Shahriar confused his receipt with a release; there was no discharge in March 2024 or later.',
         ['Did Nodi Bank release the 32 under 841-D in 2024?'],
         {5:'Registry identifies the mortgage.',8:'Bank confirms security only as of September 2023; both later accounts come from the same interested spouse.'}, 'dated-office-record interested-spouse repeat-statement', '58 − 32 without release, otherwise 58.'),
    case(lambda a:a/8+min(6,a*F(7,8)*F(2,5)), (), (19,19,19),
         'Motahar died owning 104. Keya, his wife, took 13. Adnan and Rahat each took 2/5 of 91 and Nawshin 1/5. Adnan never registered his gift; Rahat later conveyed six to Keya. Her total is unencumbered.', [],
         {10:'Death, surviving wife and children.',11:'Notarial paper expressly unregistered.',12:'Rahat registered a sale of six.'}, 'wife-share notary registered-sale', '104/8 + min(6,104 × 7/8 × 2/5).'),
    case(lambda a:min(a,41), (), (41,41,41),
         'Salma sold 41 to Rokib in 2002. The plot changed survey number in 2012. Rokib did not give any land to Jamir and there was no charge.', [],
         {15:'Full survey conversion certified.',16:'Image states 41 in digits and words.',18:'Fahima expressly withdrew the sole account of a later gift.'}, 'photo-number survey-map withdrawal', 'min(67,41); the withdrawn statement creates no branch.')]
received='2026-12-01'
paper=event('Nodi Bank (sent straight to the branch)','Consolidated security reply',
            'Harirampur branch, final reconciliation through 30 November 2026. We have never taken any mortgage from Jewel Dutta over RS 580; 841-B has no land schedule. On RS 586, Samina Habib’s mortgage 3778/2020 under 841-D remains in force over 32 decimals. There has been no release.',
            'The bank rules out the alleged charge on one plot and the alleged discharge on the other.', {1:{0:False},2:{0:False}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Advance margin',
               'Use a lending rate of 38% of clear value where the price per decimal in the file is Tk 35,000 or more. Below that threshold keep 50%. No other change.',
               'Only the two listed prices at or above the threshold qualify.',{1:F(38,100),4:F(38,100)})
