cases = [
    case(lambda a:22+min(a-22,a*old(4,3,1,2)), (), ('89287/1920',)*3,
         'Tasnim held 22 and Azhar held 72. Azhar’s registered gift added 1001/3840 of the whole 94, not of Azhar’s personal stake. The two continued farming together. No charges exist.', [],
         {1:'Original image gives four annas plus the smaller units, expressly of the full plot.'}, 'legacy-units photo-number whole-plot-denominator',
         '22 + min(72,94 × (4×240 + 3×12 + 1×3 + 2)/3840).'),
    case(lambda a,wife,sale:14+(a-14)*(F(7,8) if wife else 1)/2 + sale*min(17,(a-14)*(F(7,8) if wife else 1)/4), (True,False), ('721/16','133/2','721/16'),
         'Yasir already held 14. Hannan held 71 and left a surviving second wife Farida, son Yasir and daughters Shimu and Laila. Farida took 71/8. Yasir took half the residue; each sister took a quarter of it. Shimu was abroad and did not make the purported sale. Yasir’s total is free.',
         ['Was Farida the surviving wife when Hannan died?', 'Did Shimu execute and register a 17-decimal sale to Yasir in 2014?'],
         {5:'Death and children established; later marriage not covered.',6:'Copy supplied by Farida herself, not the marriage registrar.',9:'Shimu denies selling, opposite to the borrower’s copy.'}, 'spouse-claim multi-claim oversale personal-copy',
         'Let R=71 × (7/8 if married else 1). Yasir = 14 + R/2 + sale × min(17,R/4).'),
    case(lambda a:a-a, (), (0,0,0),
         'Faruq owns all 69 but the court has restrained mortgaging or transferring every decimal since 2023. No variation has been ordered.', [],
         {11:'Court restrained all the land.',12:'Current court status confirms no change.'}, 'full-restraint', '69 − 69.'),
    case(lambda a,sale:a-(16-6)-9*sale, (True,), (27,36,27),
         'Alpona charged the northern 16 of her 46. Six were released in 2022 leaving 10 blocked. In May 2023 she sold a separate southern nine to Mita, retaining 37 of which 27 are clear.',
         ['Did Alpona register the sale of the separate southern nine to Mita in May 2023?'],
         {15:'Initial security on 16.',16:'Only six released, ten still charged.',18:'The search misses the sale year.'}, 'partial-release missing-year',
         '46 − (16 − 6) − 9 if the sale occurred. No overlap with the security.')]
received='2026-11-02'
paper=event('Marriage Registrar, Purbapara (sent straight to the branch)','Register 57/2009 and status',
            'Marriage entry 57/2009: Hannan Wahid married Farida Chowdhury on 15 March 2009. Our linked status register lists that marriage in force until his death, 17 June 2013, with Farida recorded as surviving wife.',
            'The spouse is established. The sister’s purported sale stays open, now capped at her smaller inheritance.',{2:{0:True}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','Revised valuation',
               'For this week’s rural loans apply the special margin. Use either 35% or 45% of clear value, as appropriate. Branch instructions on which rate applies will follow.',
               'Two explicitly possible rates give different amounts and no selection criterion has been supplied.',{},False)
