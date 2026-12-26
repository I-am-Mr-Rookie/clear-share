cases = [
    case(lambda a: min(a,34), (), (34,34,34),
         'Sarwar Kabir owned all 57 decimals. His registered 2017 gift passed 34 to Tanjila Parvin. Lubna paid an advance but the promised sale never completed. No charge exists.', [],
         {1:'The registry image records 34 in both words and figures, not the transcription.', 3:'Only an advance toward a future sale.'}, 'photo-number earnest-money',
         'Gift = min(57,34); no deduction for an advance.'),
    case(lambda a:a-17, (), (42,42,42),
         'Rashed Mahmud kept his entire 59. The 17-decimal mortgage D-869 remains live. D-968 secured equipment and was released, not the land.', [],
         {5:'Bank records an active charge over 17.',6:'Discharge is for D-968 only.'}, 'loan-id collateral', '59 − 17 still charged.'),
    case(lambda a,x,y: 19 + 27*x + 36*y, (True,False), (19,82,46),
         'Nusrat Jahan began with 19. Afsar conveyed 27 of his 31 by registered deed in July 2013. Hena kept all 42; her purported line was added to a print, never executed. There were no later dealings.',
         ['Did Afsar register the sale of 27 to Nusrat in July 2013?', 'Did Hena register her sale of 36 on that deed?'],
         {11:'The office decided only the mutation application.',12:'Index search begins in 2014; neither 2013 sale is ruled out.'}, 'multiple-givers borrower-copy search-years',
         '19 + 27 if Afsar sold + 36 if Hena sold. Nusrat gains; only Afsar also speaks for his own line.'),
    case(lambda a:a/4-4, (), ('67/4','67/4','67/4'),
         'Laila Banu died owning all 83. Husband Moin Uddin took a quarter, Irfan and Mehrin divided the rest two to one, and Bithi took nothing. Four of Moin’s decimals remain restrained.', [],
         {14:'Parishad records death.',15:'Complete family entry, including surviving husband.',16:'Injunction covers only four decimals of his own share.'}, 'husband living-parent court-order', '83 × 1/4 − 4.')]
received='2026-12-28'
paper=event('District Registrar (sent straight to the branch)','Execution sheet and index',
            'বাঁশপাড়া আরএস ৮৩৫। মূল বালাম ৮১৪৬/২০১৩-তে একমাত্র বিক্রেতা আফসার দেওয়ান, ক্রেতা নুসরাত জাহান, ২৭ শতক, সম্পাদন ও নিবন্ধন ২১ জুলাই ২০১৩। হেনা সরদার এ দলিলে পক্ষ নন।',
            'The register establishes one transfer and rules out the other.', {3:{0:True,1:False}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Credit circular',
               'For all loans decided this week use 45 percent of the value of clear land instead of 50 percent. Keep the existing rounding and request cap.',
               'Direct, desk-wide replacement rate; no other rule changes.',dict.fromkeys(range(1,5), F(45,100)))
