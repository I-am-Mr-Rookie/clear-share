# R3 Web page (Sonnet 5.6 high)
Read `docs/runs/COMMON.md` first. RUN = R3. Owned: `web/**`.
TypeScript with no framework, compiled by `tsc-rs` pinned to 0.9.1 in `web/package.json` (the laptop has an older 0.4.2, so use `npx tsc-rs`). Browser ES modules, no bundler. Output in `web/dist`.
First 8 minutes: look at Mobbin (MCP, or the website in Chrome) for dense review and inbox screens, then show Koushik 3 rough HTML previews and build the one he picks. If he hasn't answered in 3 minutes, build your recommendation. Skill if Mobbin is not enough: design-taste-frontend.
User: Nasrin, a tired credit officer, on a phone or an old laptop. Calm, plain, readable. No dashboard decoration.
Screens: (1) open a desk, with progress per paper; (2) the desk: each file's decision, safe amount, low and high, what is still open, and the week plan; (3) one file: the path from starting owner to the figure, each step opening the paper with the exact words marked, a button to correct a fact, and what changed; (4) add a paper; (5) circular: how it was understood and before/after per file, then accept; (6) call chat at `/call/{call_id}` for a judge on a phone, in Bangla; (7) proof page at `/proof`; (8) unread papers, retry and the "make the next AI request fail" switch.
Work from `docs/contract.md` with a fixture made from its State example. Paper text is untrusted: use textContent, never innerHTML.
Accept: `tsc-rs` type check clean; every screen opened in a real browser at 390 px and 1280 px with no sideways scroll; Bangla renders properly.
