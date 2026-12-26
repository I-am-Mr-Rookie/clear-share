cases = [
    case(lambda a:a-28, (), (33,33,33),
         'Rehana still owns all 61. The 2024 order restrains the northern 28, was continued unchanged and has not been varied. The rest remains free.', [],
         {1:'Court image says 28, not 18.',2:'Court continued the order; a petition is not a variation.'}, 'photo-number court-order', '61 − 28.'),
    case(lambda a,sold:min(51,a)*sold, (False,), (0,51,0),
         'Sabina kept the whole plot. She left the registry before execution; the print and both affirmative accounts are inaccurate and the sale was never registered. Rasheda is Sajib’s mother and expects the loan to pay her bill. Sajib cultivated by permission only.',
         ['Was Sabina’s 51-decimal sale to Sajib actually executed and registered in 2018?'],
         {6:'Amal is the only disinterested first-hand voice.',11:'Rasheda identifies herself as Sajib’s mother and a beneficiary of the loan; the print is from Sajib himself.'}, 'cross-file-interest witness borrower-copy',
         '0 starting interest + 51 if the sale happened; Rasheda’s evidence cannot corroborate Amal under rule 11.'),
    case(lambda a:a-29, (), (39,39,39),
         'Towhid sold 29 out of 68 to Amina in 2011. She wrote a gift back for eight but never registered it. He retained 39 with no encumbrance.', [],
         {10:'Registered sale of 29.',12:'Return gift expressly unregistered.'}, 'unregistered-gift', '68 − 29; nothing returned.'),
    case(lambda a:11+min(13,a-11), (), (24,24,24),
         'Sadia held 11 and Dilruba 63. Dilruba executed and registered a gift of 13 to Sadia in April 2010 before both witnesses. No later transfer or restriction arose.', [],
         {14:'Partha personally saw execution and registration.',15:'Shaila independently saw the same transaction.',18:'Neither witness gains; the old khatian predates the gift.'}, 'two-witnesses prior-record', '11 + 13. Two disinterested first-hand accounts agree and nobody eligible contradicts them.')]
received='2026-12-14'
paper=event('Sub-Registry Office (sent straight to the branch)','Book 1 certificate',
            'Kathalbari, RS 172. Complete 2018 sale index checked for Sabina Noor as seller to Sajib Sarker. No entry. No. 2991/2018 concerns other parties in another mouza.',
            'The search covers the named sale, and the claimed number belongs elsewhere.', {2:{0:False}})
circular=event('Padmapar Bank Head Office (sent straight to the branch)','ঋণ পরিপত্র',
               'শুধু বিলকাশ মৌজার জন্য ঋণসীমা নির্ণয়ে দায়মুক্ত জমির মূল্যের ৫০ শতাংশের পরিবর্তে ৪২ শতাংশ ধরুন। অন্য মৌজার হার ও হাজারে নামানোর নিয়ম অপরিবর্তিত।',
               'Only the two Bilkash holdings use 42 percent.',{1:F(42,100),3:F(42,100)})
