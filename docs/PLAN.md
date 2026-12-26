# Clear Share: run plan
Deadline 23:00 (Koushik, from the portal). Times are Asia/Dhaka, 26 Dec 2026. Planner and integrator: this thread (Opus 5.6).

| Run | Window | Needs | Who runs it | Human owner | Prompt |
|---|---|---|---|---|---|
| T1 practice cases | done | | Astra | | 12 files, 14 events |
| T2 sealed cases | to 21:30 | | Astra | nobody opens them | running |
| R1 reader, calculator, design and model benchmark | 19:55-20:25 | T1 | this thread | Koushik picks the model | |
| R2 desk server | 19:55-20:25 | contract | Sonnet 5.6 | Kawsar | runs/R2-server.md |
| R3 web page | 19:55-20:25 | contract | Sonnet 5.6 | Koushik picks the look | runs/R3-web.md |
| R4 calls | 19:55-20:25 | contract | Sonnet 5.6 | Tonmoy | runs/R4-calls.md |
| R5 week plan, circulars | 19:55-20:25 | T1 | Sonnet 5.6 | Tonmoy | runs/R5-plan-circular.md |
| R6 public link | 19:55-20:25 | | Sol | Kawsar | runs/R6-deploy.md |
| R7 put it together | 20:25-20:55 | R1-R6 | this thread | Kawsar | |
| R8 attack | 20:55-21:20 | R7 | Astra + Fardin + Tonmoy | Fardin | runs/R8-attack.md |
| R9 fix the worst findings | 20:55-21:30 | R8 as it reports | this thread | | |
| **Core freeze** | **21:30** | | reader, prompts, calculator, model | | commit recorded |
| R10 sealed benchmark, proof page | 21:30-21:55 | T2, freeze | this thread | Koushik reads the failures | |
| R11 README, clean browser, second-person drive | 21:55-22:20 | R10 | Sol | Fardin drives it | |
| **Full freeze** | **22:20** | | only a broken public link may change it | | |
| Two timed demos, one interrupted, plus questions | 22:20-22:40 | | | Koushik; Tonmoy times | |
| **Make the repo public, or invite the judges** | **22:40** | | | Koushik | it is private until then |
| **Submit** | **22:45** | | | Koushik; Kawsar checks the receipt | |

If a core prompt or calculation changes after 21:30, the sealed run is no longer unseen. Say so on the proof page.

## Cuts, in this order
1. Custom domain. 2. Bangla farmer note. 3. Second officer review. 4. Voice. 5. Suggested call order. Never cut: PENDING on unread papers, refusing unclear circulars, the call leak check, the failure switch, the proof page.

## Triggers
- 20:25, no desk opens on the public link: stop R5 part 2 and put everyone on it.
- 20:55, calls still leak: ship only the fixed safe questions.
- 21:20, circulars wrong on any practice event: refuse that kind.
- 22:00, no working deploy of the latest commit: submit the last good one.
