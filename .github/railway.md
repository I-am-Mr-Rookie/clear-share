# Railway handoff

Use the `clear-share` service in the `clear-share` project under `rookieCoders`.
The public URL is `https://clear-share-production.up.railway.app`.

- Keep one replica, Serverless off, a volume at `/data`, and the `/health` deploy health check. Check the settings on the service as well as `railway.json`.
- Set `PORT=8080`, `DATA_DIR=/data/desks`, `CACHE_DIR=/data/cache`, and `RAILWAY_RUN_UID=0`. Railway mounts the volume as root; the entrypoint creates the two writable directories, then runs the server as UID 10001.
- Koushik sets `OPENROUTER_API_KEY` directly in Railway Variables. Never put it in an image, build argument or command.

Deploy from a clean, tested checkout of the integrated app. After the CLI is linked to the correct project, environment and service:

```powershell
$sha = git rev-parse HEAD
railway variable set --skip-deploys "COMMIT=$sha"
railway up --service clear-share --environment production --message "Clear Share $sha"
```

Check that public `/health` returns the expected `commit` and that `/` serves the app. To verify the actual data path, upload a synthetic desk with non-billing AI, change its day, redeploy, and read the same desk ID and day. Check `/health` on a phone with Wi-Fi off. If a release fails, roll back to the last healthy app deployment without replacing or restoring the volume.
