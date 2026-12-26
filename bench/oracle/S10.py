cases = [
    case(lambda a:(a-23)*F(7,8)/4+(a-23)*F(1,8)/4+min(19,(a-23)/4), (), ('165/4',)*3,
         'Munir sold 23 to the school before death. Of 89 left, widow Shamsun took an eighth and Jahangir, Sajeda and Fahmida divided the balance 2:1:1. When Shamsun died without remarrying her eighth went to the same children 2:1:1. Fahmida gave Sajeda 19 in 2022. No restraints followed.', [],
         {1:'School bought 23 before either death.',2:'First death and children of both spouses.',3:'Widow then died with no new spouse.',4:'Gift from sister after both deaths.'}, 'successive-estates prior-sale',
         '89 × 7/8 × 1/4 + 89 × 1/8 × 1/4 + min(19,89/4).'),
    case(lambda a,sale:min(32,a)*sale, (True,), (0,32,32),
         'Gopal registered a sale of 32 to Dipali on 19 Bhadra 1407. No later dealings occurred. The 2008 survey renumbered the parcel without splitting it. Neither initial search covered that original sale.',
         ['Did Gopal convey 32 to Dipali by registered sale on SA 374 in 2000?'],
         {6:'The old number was 374; SA 1492 was unrelated.',8:'Correct year but wrong old plot.',9:'New-series result starts in 2008.'}, 'survey-conversion copy wrong-index',
         'Dipali starts at zero and takes min(56,32) only if the copied transaction is genuine.'),
    case(lambda a:a, (), (79,79,79),
         'Rayhan held 79 throughout. The registered agreement with Zainab never led to a transfer; her advance was returned. The separate machinery loan had no land charge.', [],
         {11:'Registered agreement only, sale still in the future.',13:'Registry confirms absence of completed sale.',14:'Bank never took land.'}, 'registered-agreement unsecured-debt', '79 − 0; registering the agreement does not make it a sale.'),
    case(lambda a,second:13+min(43,51-27)+min(18,24)*second, (False,), (37,55,37),
         'Nigar held 51, Niloy 24 and Imran 13. Nigar first sold 27 to Sayeed in Ashar. Her later promise of 43 to Imran in Srabon passed only 24. Niloy never executed the supposed second leaf, so Imran held 37 without encumbrance.',
         ['Did Niloy sell 18 as a second vendor on the continuation of 6348/2012?'],
         {16:'The image dates Nigar’s signature to Srabon, not Ashar. The registry certifies only the first leaf.',17:'Earlier Ashar execution already passed 27 to Sayeed.'}, 'photo-month order-cap partial-office-record separate-givers',
         '13 + min(43,51 − 27) + 18 if Niloy sold. The first leaf cannot settle a separate giver on the missing leaf.')]
received='2026-10-27'
paper=event('Sub-Registry Office (sent straight to the branch)','Conserved second leaf',
            'হরিপুর আরএস ১৩৬৮। মূল ৬৩৪৮/২০১২ এর পরের পাতায় সীমানার বর্ণনা মাত্র। নিবন্ধন বহিতে নিগার আখতার একমাত্র বিক্রেতা। নিলয় কবিরের কোনো সম্পাদন বা নিবন্ধন এই দলিলে নাই।',
            'The registrar’s complete record excludes the supposed second giver and leaves the first sale unchanged.',{4:{0:False}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Credit committee circular',
               'Set the loan limit at 44% of clear land value for applications requesting more than Tk 600,000. Retain 50% for all other applications. Round limits down as usual before comparing with the request.',
               'The application amount selects the first and fourth files, not the eventual payout.',{1:F(44,100),4:F(44,100)})
