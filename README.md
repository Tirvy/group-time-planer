# Raid Scheduler

Telegram bot + Telegram Mini App for coordinating recurring weekly group availability. The initial example is organizing a regular World of Warcraft Mythic+ group, but the product is game-agnostic.

## Product in one sentence
A group shares a calendar for the coming 1–4 weeks where each member marks when they are **available**, sees everyone's individual availability in their own timezone, and gets a ranked view of the best overlapping times.

## Documentation map
- [`docs/01-product-requirements.md`](docs/01-product-requirements.md): scope, terminology, product rules.
- [`docs/02-user-stories-and-acceptance.md`](docs/02-user-stories-and-acceptance.md): user stories and testable acceptance criteria.
- [`docs/03-ux-and-telegram-flows.md`](docs/03-ux-and-telegram-flows.md): bot commands, Mini App screens and interaction flows.
- [`docs/04-architecture.md`](docs/04-architecture.md): stack, components, deployment and technical boundaries.
- [`docs/05-data-model.md`](docs/05-data-model.md): SQLite schema and invariants.
- [`docs/06-api-contract.md`](docs/06-api-contract.md): Mini App API contract.
- [`docs/07-security-and-telegram.md`](docs/07-security-and-telegram.md): Telegram authentication, invitations and operational security.
- [`docs/08-implementation-plan.md`](docs/08-implementation-plan.md): phased delivery plan.
- [`docs/09-decisions-and-open-questions.md`](docs/09-decisions-and-open-questions.md): locked decisions and explicitly deferred features.

## Current MVP boundaries
- Rust backend: `teloxide` + `axum` + `SQLx`.
- SQLite database in project-local `data/app.db`, excluded from Git.
- Vue 3 + Vite + Vuetify frontend.
- Telegram Mini App authentication must be validated server-side.
- 1–4 planned Monday–Sunday weeks, 30-minute resolution. The creator chooses the horizon at group creation; the owner can change it later with `/period`.
- The plan is anchored to an absolute Monday, so past weeks keep their dates. The Mini App opens on the current week and shows a notice when the period has ended.
- Each planned week has independent availability and setup state; the Mini App switches between weeks and can copy one week to all others.
- Re-planning preserves availability by date and copies each member's latest saved pattern into new dates as an unsaved draft.
- Per-user IANA timezone, selected on first calendar opening; same timezone controls preference interpretation and display.
- Display the selected planned Monday–Sunday in the viewer's timezone.
- Maximum 20 members per group.
- Click and drag calendar editing with temporary drafts, undo and redo.
- Members can view every member's individual calendar.
- Timetable PNG generated from SVG; `/besttime` ranks declared availability for the current planned week.
- No automated database backup feature in MVP.

## Important product language
A selected slot means the member is **available**. An unselected slot means **unavailable**. The ranking reflects what members declared for the week; it is not a live presence check.

## Development

Requirements: Rust 1.90+, Node.js 24+.

```bash
# 1. Backend (from the repository root)
cp .env.example .env          # optional; defaults work for local development
cargo run -p raid-scheduler-backend

# 2. Frontend dev server (separate terminal)
cd frontend
npm install
npm run dev                   # http://localhost:5173, proxies /api and /health
```

Production build and single-process run:

```bash
cd frontend && npm run build && cd ..
cargo run -p raid-scheduler-backend --release
# Backend serves frontend/dist on http://127.0.0.1:8080 and exposes GET /health
```

Checks:

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test                       # also regenerates frontend/src/types/generated
cd frontend && npm run typecheck && npm test && npm run build
```

API response types are generated from the Rust DTOs with `ts-rs`. Run `cargo test` after changing a DTO and commit the updated files under `frontend/src/types/generated/`; CI fails when they are stale.

### Telegram bot
- Put the token from @BotFather into `TELOXIDE_TOKEN` in `.env` or the environment. Without a token the backend runs API-only and logs a warning.
- Implemented commands: `/start`, `/create`, `/groups`, `/calendar`, `/period`, `/invite`, `/members`, `/leave`, `/transfer`, `/delete`, `/besttime`, `/timetable`, `/help`. All bot text is Russian; command identifiers are English.
- `/create` asks for a group name, then for a planning horizon of 1–4 weeks. A successful creation immediately returns the group's invitation deep link, so the owner can share it without running `/invite` separately. `/groups` lists memberships and lets the user choose the active group.
- `/period` is owner-only. It starts a new 1–4 week period from the current Monday, keeps availability for overlapping dates, and copies each member's latest saved pattern into new dates as an unsaved draft.
- `/invite` (owner only) creates a Telegram deep link. Opening the link shows a read-only preview; joining requires the explicit «Вступить в группу» button, and capacity/membership are revalidated at confirmation. The invitation message has a revoke button.
- `/members` shows the owner first, then other members, with setup status. `/leave`, `/transfer` and `/delete` require confirmation and revalidate permissions server-side.
- The active group and a pending "create" prompt are kept in memory for the single backend instance. After a restart the bot asks the user to choose again instead of relying on stale context.
- The bot token is never logged; configuration redacts it in debug output.

### Telegram Mini App
- The frontend loads the official Telegram Web App SDK and sends the raw `initData` as `Authorization: tma <initData>` on API requests. The backend validates the HMAC signature with the bot token and rejects stale data (`INIT_DATA_MAX_AGE_SECS`, default 24 hours).
- No app session cookie or client-provided user ID is trusted; every protected route resolves identity from validated `initData`.
- API endpoints in this phase: `POST /api/auth/telegram`, `GET /api/me`, `PUT /api/me/timezone`, `GET /api/groups`, `GET /api/groups/{group_id}/preferences`, `PUT /api/groups/{group_id}/preferences`, `GET /api/groups/{group_id}/calendar?week=N`, `GET /api/groups/{group_id}/members/{member_id}/calendar?week=N`, `GET /api/groups/{group_id}/best-time?week=N`, `GET /api/groups/{group_id}/timetable.png?week=N`. `week` is zero-based and defaults to the first planned week; the Mini App opens on the week containing today.
- On the first calendar opening the Mini App requires an explicit IANA timezone choice. The same timezone interprets the user's recurring preferences and displays schedules. Changing it later requires a confirmation that explains both effects.
- The Mini App lists the user's groups, lets them choose one explicitly when several exist, and shows the selected planned Monday–Sunday 30-minute grid. It opens on the current planned week; week buttons switch between the 1–4 planned weeks, and unsaved drafts survive switching. Tap toggles a slot; pointer drag paints or erases a range. Vertical touch scrolling is preserved, and keyboard activation works.
- The editor keeps temporary drafts with undo/redo (buttons and Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z); one pointer gesture is one undo step. «Скопировать неделю» copies the current draft to all other planned weeks after confirmation. «Очистить» was replaced by undo.
- Saving submits changed weeks plus a pending week the member explicitly saves. Selected slots mean **available**; empty slots mean **unavailable**. Saving an empty week is valid and marks that week completed (the member is unavailable all week); the UI distinguishes pending setup from completed-empty.
- Combined, individual and best-time views follow the same selected week. The member's overall setup completes only when every planned week has been saved at least once.
- Selected cells use the member's stable group color. The owner receives a best-effort notification when a non-owner's saved preferences change.
- The combined view converts every member's intervals for the selected planned week into actual instants in the viewer's timezone, then shows 15-minute viewer slices with member color dots. The individual member view lists exact converted time ranges by day and shows the member's own timezone and current offset. The reference-week dates and viewer timezone are always shown.
- The Mini App follows Telegram's light/dark theme, including theme changes while it is open. Icons are inline SVG paths and the read-only tabs are lazy-loaded, keeping the transferred payload small.
- DST policy: ambiguous local times use the earlier offset; nonexistent local times advance by the gap. Converted segments are split at viewer DST boundaries so wall-clock ranges stay ordered.
- The best-time ranking counts configured members whose converted interval fully covers each boundary range. Pending members are excluded; completed members with an empty calendar stay in the denominator. Adjacent ranges with the same count and the same members are merged, each range lists which members are available, and the list can be filtered to ranges with at least two members.
- `/timetable` and `…/timetable.png` render the same converted calendar model as the interactive combined view to PNG using `resvg`. Russian text requires system fonts on the deployment host (for example `fonts-dejavu-core` on Linux).
- Outside Telegram the UI shows an "open via Telegram" state; there is no development auth bypass.
- The Mini App requires HTTPS in production. Set the Mini App URL in @BotFather to the HTTPS origin served by the backend.

### Data and operations
- SQLite lives at the project-local `data/app.db`; the directory is created at startup.
- The database file is created only when missing. Startup, migrations and upgrades never delete or recreate it.
- SQLx migrations are embedded in the backend and applied automatically at startup. They are forward-only and never rewrite existing data.
- `data/`, `.env` and SQLite sidecar files are ignored by Git.
- **No automated backups are included in the MVP.** Losing `data/app.db` means losing all groups and preferences permanently.
- Keep the database on a local filesystem, not a network share.
- Telegram Mini Apps require HTTPS in production; terminate TLS in a reverse proxy and forward to the backend.

## Deployment

Docker Compose with Caddy is the included deployment path. It runs one backend
container and Caddy for automatic HTTPS.

Prerequisites: a Linux server with Docker/Compose, a DNS record for the domain
pointing at the server, and ports 80/443 reachable.

```bash
cp .env.example .env
# Set TELOXIDE_TOKEN and DOMAIN in .env. PUBLIC_BASE_URL is set by Compose as
# https://DOMAIN and enables the bot's "Открыть календарь" Web App button.

mkdir -p data
sudo chown -R 10001:10001 data    # Linux bind-mount permissions

docker compose up -d --build
docker compose logs -f backend
```

Caddy obtains a TLS certificate automatically. Verify:

```bash
curl -fsS https://YOUR_DOMAIN/health
```

Then configure @BotFather:
- set the Mini App URL to `https://YOUR_DOMAIN/`;
- optionally set the bot menu button to the same URL.

### Persistence, restarts and migrations

- The database is bind-mounted from `./data` to `/app/data` in the container.
- `docker compose restart backend` preserves the database; pending migrations
  are applied at startup without recreating tables.
- Never delete `./data` to “fix” a deployment. It is the only copy of the data.
- **No automated backups are provided.** If you need a manual backup, stop the
  backend first and copy `data/app.db` (and its `-wal`/`-shm` files if present),
  then start it again. Data loss without a manual backup is permanent.

### Non-Docker deployment

Build the frontend and backend, then run the single backend binary behind an
HTTPS reverse proxy:

```bash
cd frontend && npm ci && npm run build && cd ..
cargo build --release -p raid-scheduler-backend

APP_BIND_ADDR=127.0.0.1:8080 \
DATABASE_PATH=data/app.db \
FRONTEND_DIST=frontend/dist \
PUBLIC_BASE_URL=https://YOUR_DOMAIN \
TELOXIDE_TOKEN=... \
./target/release/raid-scheduler-backend
```

Install Cyrillic-capable system fonts (for example `fonts-dejavu-core` on
Debian/Ubuntu) so `/timetable` PNG text renders. Use systemd or another process
supervisor, and point the proxy at `127.0.0.1:8080`.

### Railway (or any Docker PaaS)

The included `Dockerfile` runs as a single container and binds to `$PORT`
(default `8080`), so it deploys to Railway without extra build configuration:

```bash
railway login
railway init --name group-time-planer
railway add --service backend
railway volume add -m /app/data        # persistent SQLite database

railway variable set \
  DATABASE_PATH=/app/data/app.db \
  FRONTEND_DIST=/app/frontend/dist \
  PUBLIC_BASE_URL=https://YOUR_RAILWAY_DOMAIN \
  TELOXIDE_TOKEN=<token> \
  --skip-deploys

railway domain --service backend       # generates the public HTTPS URL
railway up                             # builds and deploys the working tree
```

`PUBLIC_BASE_URL` must match the generated domain so the bot's "Открыть
календарь" Web App button works; point the @BotFather Mini App URL at the same
origin. The entrypoint hands the mounted volume to the unprivileged `app` user,
so the database survives redeploys — never detach or delete the volume to "fix"
a deployment.

