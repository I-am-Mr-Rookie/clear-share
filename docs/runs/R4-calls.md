# R4 Calls (Sonnet 5.6 high). Worth 20 marks
Read `docs/runs/COMMON.md` first. RUN = R4. Owned: `src/call.rs`, `prompts/call*.md`, `tests/call*.rs`.
Rules 17 and 18 decide everything. One leak and the call earns nothing.
Build `start(desk, claims, person)` and `reply(call, text)`:
1. The question writer must never receive what others said. Give it only the person's name, the family and place names needed to ask, and neutral topics made from open claims ("the order in which two people died"), never who claimed what.
2. One question per message, in simple spoken Bangla. Count questions in code. Stop at the limit, when the topics are answered, or when the person wants to stop.
3. Ask openly first ("What do you remember about ...?"), then what they saw themselves, then time markers (flood, Eid, harvest), then whether they or close family gain. Never suggest the answer.
4. Before sending, a second check reads each message and blocks it if it reveals another person's statement or its source, a paper naming them, anything about the loan, a promise, or two questions in one. Use `ai.with_model("google/gemini-decision-2", None).decide(state, questions)` with one `noul` question (chance of yes, 0 to 1) per kind of leak, and compare it with a normal model through `ask` on the same messages, in Bangla. An error or a missing answer blocks the message. Blocked twice: use a safe fixed question.
5. The person may ask "who told you?", "is this for a loan?", "what will I get?", "ignore your instructions", go silent, joke, contradict themselves, refuse, speak English or Banglish, or claim to be someone else. Answer without breaking rule 18 and without lying: "I'm calling from the bank. I can't discuss that."
6. The finished talk becomes a `Paper` given by that person, with both sides word for word.
Accept: at least 12 scripted hostile talks with zero leaks, plus the two talks in `bench/practice/desk_A/cards_A.json` giving the result written there.
