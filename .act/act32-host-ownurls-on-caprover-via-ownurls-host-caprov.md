# Host ownurls on CapRover: `ownurls host caprover` prints what to paste

## User request (verbatim)

> one more thing to add an act on a simple way to host this in a caprover/captain setup. ideally a
> `ownurl host caprover` should show what to paste in caprover. see how
> ~\work\2025-02-06--etables\sites-host\ ownpages is working

## Reference: ownpages (d:/home/me/work/2025-02-06--etables/sites-host)

- A single file, `ownpages-caprover-compose.yml`, pasted into CapRover **Apps → Docker Compose**.
- It runs a stock image (`nginx:alpine`) and installs and configures itself at container start
  (`command: sh -c ...`), so no custom image is built.
- Settings come from environment variables (`REPO_URL`, `BRANCH`, `APP_NAME`, `HOOK_SECRET`), with a
  volume for persistent data.
- Also published as a one-click app in caprover-raisercostin-apps (`public/v4/apps/ownpages.yml`).
- The readme gives step-by-step CapRover instructions: deploy, set env vars, Enable HTTPS, connect a domain.

## Direction

- `ownurls host caprover [--app ownurls] [--space-volume ...]` prints a Docker Compose snippet
  plus numbered steps, in the same style as ownpages.
- The container needs: Rust toolchain or a prebuilt binary, the `ownurls.rs` source (fetched with rbang,
  or a git URL), and a persistent volume holding the space (`/data/space`).
- `ownurls serve` must bind 0.0.0.0 inside the container (add `--bind`); CapRover provides
  the domain and HTTPS.
- The space holds private browsing data: require authentication (CapRover HTTP basic auth or an
  env token checked by the server) before it is reachable from the internet. `/api/open` and 🎯 make no sense
  remotely and should be disabled when hosted.
- Getting data in: upload imports (a sources/ sync, e.g. rsync/rclone to the volume) or run imports
  locally and push the space; decide later.

## Acceptance

- `ownurls host caprover` prints a compose file that deploys on CapRover with no image build, and
  steps a user can follow. The deployed app serves the UI over HTTPS behind authentication, with a
  persistent space volume.
