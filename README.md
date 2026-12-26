# Clear Share

A bank officer opens a desk of land papers. Clear Share reads every paper, works out how much can safely be lent on each file, plans the week's checks and calls, and changes its answer correctly when a paper, a person or head office says something new.

Live: https://clear-share-production.up.railway.app

Built by team rookieCoders (Koushik, Kawsar, Tonmoy, Fardin) during the mock hackathon of 26 December 2026.

## How it works

1. **The AI reads, our code calculates.** GPT-6.1 Terra reads the whole desk, photos included, and returns facts: who died, who sold what, who said so, and the exact words. Code then checks that every quote really is on that paper. A paper with a wrong quote is refused, and its files wait.
2. **The calculator** (`src/engine.rs`) applies the bank's rules with exact fractions. It decides which claims are proved, tries every possibility for the ones still open, and keeps the lowest and highest clear land. The same facts always give the same figures.
3. **A second reading** goes straight from the papers to the figures in one request. Where it differs from the calculator, the papers are read again with both answers in view. If they still differ, the file says so, its range covers both, and the safe amount uses the lower one.
4. **A later paper** is read on its own with the rest of the desk beside it, so earlier readings and corrections stay as they were.
5. **Calls**: the AI writes each Bangla question from neutral topics. It is never shown what others have said, the loan or the papers. A word filter, a decision model and a second chat model must all pass a message before it is sent. If they cannot, a fixed safe question is sent.
6. **Circulars**: two different models read the circular into the same list of allowed changes. If they differ, each looks again with the other's answer in view. A rule with two meanings ("lower the rate by 10%") is shown both ways for the officer to choose; if the readers still differ, or the rule cannot be expressed exactly, it is refused. Nothing changes before she accepts.
7. **When the AI does not answer or a photo cannot be read**, the paper is shown as unread, every file it could change becomes Waiting, and Retry reads it again. "Fail the next AI request" on a desk really sends that request to a dead address.

Known limit: the app treats sales and gifts as one kind of transfer. A circular that eases the proof for gifts only ("one witness is enough for a gift") is applied to sales as well. The officer sees every changed file before she accepts.

| Where | What |
|---|---|
| `src/reader.rs`, `prompts/facts.md` | reading papers into facts, checking quotes |
| `src/second.rs`, `prompts/single.md`, `prompts/recheck.md` | the second reading |
| `src/engine.rs`, `src/dates.rs` | the calculation |
| `src/plan.rs` | the week's plan |
| `src/call.rs`, `prompts/call*.md` | calls and the leak checks |
| `src/circular.rs`, `prompts/circular.md` | circulars |
| `src/server/`, `src/store.rs` | the web server and saved desks (JSON files) |
| `web/src/` | the page, in TypeScript |
| `docs/contract.md` | the web API |

## Run it

You need a recent stable Rust and Node 24.

```sh
export OPENAI_API_KEY=...        # reads papers and circulars, writes call questions
export OPENROUTER_API_KEY=...    # the leak checks and the second opinion on circulars
cd web && npm ci && npm run build && cd ..
cargo run --release
```

Open http://localhost:8080 and upload a desk as a zip that holds `desk.json` and its `photos` folder. With only the OpenRouter key, everything goes through OpenRouter.

Other settings: `PORT`, `DATA_DIR` (saved desks), `CACHE_DIR` (stored AI answers), `MODEL`. `docker build .` makes the image we deploy; `.github/railway.md` has the deployment steps.

## Tests

```sh
cargo test                       # no AI, no cost
cd web && npm run check
```

The tests marked `ignored` talk to the real AI: `cargo test -- --ignored --nocapture`.

## How accurate is it?

The measured results are on the [public results page](https://clear-share-production.up.railway.app/proof), and in `bench/results/`. Each test set was committed before its run and run once on frozen code.

| All three figures right | Clear Share | One prompt | Clear Share lent above the true limit |
|---|---|---|---|
| First set, 40 files | 32 | 40 | Tk 1,93,000 |
| Second set, 40 files | 22 | 28 | Tk 1,27,000 |
| Third set, 40 files | 31 | 40 | Tk 2,64,000 |
| **Fourth set, 20 files, after adding the second reading** | **19** | **19** | **Tk 0** |

One prompt beat us three times, so we built it in as the second reading. The app is now about as accurate as one prompt and costs about six times as much. We keep the calculator because every figure can be followed back to words on a paper, a wrong reading can be corrected, and a circular changes a rule in code. The results page explains the limits of these tests.

To measure again:

```sh
cargo run --release --bin bench -- --desks bench/sealed4 --arms app,single
```

## AI used

In the app: GPT-6.1 Terra (OpenAI) for reading papers, circulars and writing call questions; Claude Haiku 5.5 (Anthropic, through OpenRouter) for the second reading of circulars and the leak check; Gemini Decision 2 (Google, through OpenRouter) for the leak check only.

Coding assistants: Claude Opus 5.6 planned, wrote the calculator and the reader, and joined the parts. Claude Sonnet 5.6 agents wrote the server, page, calls and planner, and GPT-6.2 Sol the deployment. GPT-6.3 Astra redid the front end, attacked the finished app and wrote the test desks with the programs that work out their answers (`bench/oracle*`), so the test papers and the reading model come from the same company. GPT-6.3 Astra and Claude Sonnet 5.6 agents checked the answers of the third and fourth sets.

## Credits

Rust: axum, tokio, reqwest, serde, serde_json, base64, sha2, zip and futures. TypeScript is compiled with tsc-rs. The typefaces are DM Sans, Inter and Noto Sans Bengali (SIL Open Font License). The look follows Mercury's banking screens, studied on Mobbin. The practice desks, rules and brief are the organisers'. No code came from earlier projects.
