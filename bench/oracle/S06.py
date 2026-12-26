cases = [
    case(lambda a,sale,gift:min(49,a-18*sale-21*gift), (True,True), (34,49,34),
         'Firoz owned 73. He sold 18 to Dilara in 2003, gave 21 to Bina in 2005, and then contracted to sell 49 to Badrul in 2007. All were registered; Badrul obtained only the remaining 34 and no charge followed.',
         ['Did Firoz register the 18-decimal sale to Dilara in 2003?', 'Did he register the separate gift of 21 to Bina in 2005?'],
         {3:'Registry proves the 49-decimal promise in 2007.',4:'The negative portion of the index return skips both alleged years.'}, 'nonlinear-cap multiple-claims missing-years oversale',
         'min(49,73 − 18s − 21g); either earlier deed alone leaves enough but both together reduce the sale.'),
    case(lambda a:a*F(7,8)/3, (), ('679/24',)*3,
         'Nashid died holding all 97. Momena took one eighth and Nayan and Shaila split the remainder two to one. Nayan later gave five of his own decimals to Momena. Shaila retained her inheritance free and clear.', [],
         {7:'Full family and death recorded.',8:'Later gift went to the mother, not from or to Shaila.'}, 'daughter-share unrelated-transfer', '97 × (1−1/8) × 1/3.'),
    case(lambda a:a, (), (43,43,43),
         'Afzal owned the whole 43 throughout. The 2021 injunction initially covered it all; the court dismissed the suit and withdrew the injunction in March 2025. There is no other restraint.', [],
         {11:'Temporary restraint tied to this suit.',13:'Court expressly withdrew the order.'}, 'order-vacated', '43 − 0 after withdrawal.'),
    case(lambda a,buy,release:9+31+19*buy-12*(not release), (False,True), (28,59,40),
         'Panna began with nine and received a 31-decimal gift in 2007. The supposed additional sale was never signed or registered. Monai took 12 of the gift as security and released it in 2019. Jahura retained 47.',
         ['Did Jahura register the additional sale of 19 in 2011?', 'Did Monai discharge G-832 in 2019?'],
         {15:'Gift settled.',17:'Bank identifies the 12 charged from the gift.',19:'Search is for RS 421 instead of 412.'}, 'wrong-plot independent-claims mortgage-release',
         '9 + 31 + 19 if purchased − 12 unless released; the collateral comes entirely from settled land.')]
received='2026-11-24'
paper=event('District Registrar (sent straight to the branch)','Returned volumes',
            'পঞ্চবাড়ি আরএস ১৭২৬। ফিরোজ মাতুব্বরের নিবন্ধিত হস্তান্তর: ২২ নভেম্বর ২০০৩ দিলারা সুলতানার নিকট বিক্রয় ১৮ শতক, ৭ জুন ২০০৫ বীনা মাঝিকে হেবা ২১ শতক। উভয়টির সম্পাদন ও রেজিস্ট্রি একই দিনে, নিজ নিজ তারিখে।',
            'Both earlier dealings are now established; the later sale cannot convey more than remained.', {1:{0:True,1:True}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Winter crop directive',
               'For every plot of total area strictly greater than 80 decimals use 55 percent of clear value in the limit calculation; apply the existing rounding and request cap. Test the entire plot, not the share.',
               'Whole-plot area selects Barakanda 725 and Panchbari 412.',{2:F(55,100),4:F(55,100)})
