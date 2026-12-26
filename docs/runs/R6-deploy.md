# R6 Public link (Sol high), with Kawsar
Read `docs/runs/COMMON.md` first. RUN = R6. Owned: `Dockerfile`, `railway.json`, `.dockerignore`, `.github/**`.
Railway CLI is signed in as Koushik, workspace rookieCoders. Create a NEW project `clear-share`. Don't touch any other project.
`src/main.rs` is still empty and belongs to R2. On your branch only, use a temporary server with `/health`, and leave it out of what you hand over.
1. Multi-stage Dockerfile: dependencies cached in their own layer, Rust release build, `web` built with tsc-rs 0.9.1 if `web/package.json` exists, small Debian runtime, non-root user. Listen on `0.0.0.0:$PORT`.
2. One service, one replica, a volume at `/data` with `DATA_DIR=/data/desks` and `CACHE_DIR=/data/cache`. Health check `/health`. App sleeping off.
3. Ask Koushik to paste OPENROUTER_API_KEY into Railway variables himself. Never print it.
4. Get a skeleton live first, then time a full deploy. Over 4 minutes: build the image on the AWS box and push it instead.
5. Only when all else works: `clear.rookiecoders.tech` through the Cloudflare CLI. Ask Koushik to sign in then. The Railway address stays the one we submit.
Accept: `/health` answers from a phone on mobile data; a desk survives a redeploy; the time per deploy is reported.
