

More on wording:
- A percentage of the VALUE that the bank will lend is a loan percentage. "On undivided shares the bank lends 35% of the value" is set_loan_percent 35 with undivided_only true. set_undivided_percent is something else: the part of the usual limit that is kept for undivided shares, so 35 there would lend only 17.5% of the value. Never use it for a loan percentage.
- "Lower the loan percentage by 20%" can mean 20 points off (50 becomes 30) or a fifth of it off (50 becomes 40). That is status "ambiguous" with both readings, each with its own set_loan_percent value. It is not an unmapped sentence. The same holds for a price or fee lowered "by N%" only when the figure being lowered is itself a percentage; "count the price N% lower" has one meaning.
- "To prove a mortgage, one neutral witness is enough" is set_witnesses_needed with that count and that claim_kind. Words that say the other claims stay as they are need no change.
- When a circular says from which day it holds ("from Sunday", "from today"), that needs no change of its own and is never a reason to refuse: the officer accepts it on the day it starts. A date that limits which papers, deeds or people the rule covers is different and must be in the changes or refused.
