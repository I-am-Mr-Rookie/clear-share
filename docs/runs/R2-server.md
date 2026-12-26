# R2 Desk server (Sonnet 5.6 high)
Read `docs/runs/COMMON.md` first. RUN = R2. Owned: `src/main.rs`, `src/server/**`, `src/store.rs`.
Build the axum server for every row of `docs/contract.md` except the bodies of calls, circulars and the week plan. Other runs are writing those modules, so do not import them. Answer 501 with a plain sentence and keep each one in a small handler of its own, so the planner can connect it in R7.
Must hold:
1. The zip has one top-level folder with desk.json and photos/. Reject bad zips, path escapes and more than 30 MB with a plain sentence.
2. State is kept in `DATA_DIR` (default `data/desks`), one JSON file per desk plus its photos, written to a temp file and renamed. A restart loses nothing.
3. Reading uses `reader::read_paper` per paper in parallel, then `reader::link`, then `engine::calculate` per file. One failed paper must not stop the others. Retry reads only that paper.
4. A file is PENDING with a null result while any unread or in-progress paper could affect it. We can't know what an unread paper says, so by default it could affect every file.
5. Figures depend only on the set of papers, corrections and accepted circulars, never on arrival order. Sort by doc_id before linking.
6. Every change adds a history entry with before, after and the exact words. Files whose figures did not change get no entry.
7. `fail-next` uses `Ai::broken()` for that desk's next AI request only.
8. Serve `web/dist` as static files.
Accept: integration tests with a fake AI answer for upload, retry after failure, arrival order (3 orders give identical figures), reset, correction, restart.
