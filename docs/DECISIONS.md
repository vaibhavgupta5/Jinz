# Decisions and assumptions

- Package manager for the web app is npm, because pnpm is not available under the system mise setup. Can switch to pnpm later.
- `just` is not installed, so a Makefile is used for dev commands.
- Light-mode brand green was darkened to oklch(0.52 0.15 152) so white button text passes 4.5:1 contrast.
- The shadcn CLI installed an unrelated npm package named `cn` and imported from it. Removed it and pointed imports at `@/lib/utils`.
- TypeScript 7 removed `baseUrl`, so the `@/*` alias uses `paths` only.
- Login page and sidebar credits are placeholders until the auth and billing phases.
- BullMQ for Rust (`bullmq-official` 1.5.2): the README example is out of date. Real constructors are `Queue::with_options(name, QueueOptions)` and `Worker::with_options(name, closure, WorkerOptions)`, and jobs are added with the `queue.add(name, data).attempts(..).backoff(..).delay(..).job_id(..)` builder. Delayed jobs, retries with backoff and job-id de-duplication are covered by tests in `crates/queue/tests`.
- Per-queue rate limiting in BullMQ is not used yet. WhatsApp pacing uses one queue per account (concurrency 1) plus delayed jobs, as in the spec.
- `/me` returns each org as `{id, name, role}`. Non-members get 403 (never 404) for org routes so org ids cannot be probed.
- API tests need two containers: Postgres on port 54398 (`make db-test` starts it) and Valkey on 63791. They skip with a message if those are not running.
- Auth supports an HS256 secret or a JWKS file. JWKS verification with real keys is untested so far (only the HS256 path has tests).

## Build status (honest)
- Campaign engine lives in `apps/api/src/engine.rs` for now (needs a worker binary to call `run` on a schedule; not wired).
- `jinz_wa::Sender` and `jinz_carrier::Carrier` have fakes only. The real whatsapp-rust and Plivo clients are not built; they need a phone / carrier account.
- WhatsApp price per message (10 paise) is a placeholder in `supabase/migrations/..06_rates_seed.sql`.
- Web login is still a placeholder; screens read `VITE_API_URL`, `VITE_DEV_TOKEN`, `VITE_ORG_ID`.
- BYOK keys are stored encrypted but not yet tested against the providers (status stays "unknown").
- API now needs `MASTER_KEY` (base64, 32 bytes) and optionally `RAZORPAY_WEBHOOK_SECRET`.
- Storage is Supabase Storage (S3 API), not Cloudflare R2. Env vars are `STORAGE_*`. Region comes from Dashboard > Storage > S3 Connection. Keep buckets private; use signed URLs. Untested until the first upload code exists.
- Migrations are applied by hand with psql (no tracking table yet). Live Supabase DB is at migration 011 (applied 2026-11-28). New migrations: run `psql "$DATABASE_URL" -v ON_ERROR_STOP=1 --single-transaction -f <file>`.
- Razorpay order creation and checkout are written but untested against Razorpay (no account yet). Signature verification and crediting are tested.
- Agents are saved configuration only; nothing runs them (no carrier). Calls page lists rows from `calls`, which nothing writes yet.
- Team invites work as a link the owner copies (no email sending yet).
- Campaign engine v2 (2026-11-28): retries, pacing presets, batches, schedule and window, several numbers (spread evenly by default), A/B (manual winner), clone, name fallback, health endpoint. Spec and decisions: docs/PLAN-campaigns-v2.md. Answers given: spread evenly, manual A/B winner, Quick preset allowed, sending window defaults to 24 hours, GitHub remote and hosting to come.
- Flows (2026-11-28): graph builder (React Flow 12.4.4, pinned because 13 changed the API), engine in apps/api/src/flow.rs, graph rules in crates/wa/src/flowgraph.rs. Flows sit beside the older Automations (simple step lists); merging them is not done. Messages from flows and automations are spaced 10 to 25 seconds apart per number by the WhatsApp service.
- NOT built yet: design-pass items (keyboard shortcuts, saved views, undo toasts, status dots instead of pills). Confirm dialogs now use the app's own dialog.
- GitHub workflows are written in .github/workflows but have never run (no remote yet). The watchdog stays off until the repository variable JINZ_API_URL and secret JINZ_ADMIN_PASSWORD are set.
- The API integration tests skip themselves (and still print "ok") when the test Postgres on port 54398 is not running. Start it with `docker start jinz-pg` before trusting a green run.
- Inbox scope per number (`wa_accounts.inbox_scope`, default `known`): the engine drops incoming chats from people who are not in Contacts (added/imported, or messaged from here). Set to "Everyone who writes" in Settings to catch new leads; then the "new person messages" automation can start too.
- Phone calls (2026-11-28, migration 012): one-way calls through Edesy (`apps/api/src/edesy.rs`, `voice.rs`). We dial, speak a text (Edesy's standard voice) or play an uploaded MP3/WAV, then the call ends. No talking back, no AI conversation; AI agents page is "coming soon". AI only writes the words, with the customer's own Gemini/OpenAI/Claude key (BYOK). Custom voices and cloning come later.
- Edesy account: ours only. `EDESY_API_KEY` (key from voice-app.edesy.in, API Keys page, starts with sk_) and `EDESY_FROM_NUMBERS` (numbers we bought there, comma separated) are set in the environment. Customers never see them and pay Jinz credits at rates key `call.outbound.per_min`, answered calls only, 60-second pulse. `EDESY_BASE_URL` overrides the API address. Call results are read by polling Edesy (no public webhook needed). The worker loop runs inside the API process.
- Uploaded recordings go to Supabase Storage (bucket from `STORAGE_BUCKET`) through its HTTP API with the service key; Edesy gets a 24-hour signed link when each call is placed. Needs `SUPABASE_URL` and `SUPABASE_SERVICE_ROLE_KEY`.
- Call campaigns are `campaigns` rows with goal `voice_broadcast`; every person is a `calls` row. They are left out of the WhatsApp campaign list. The sender confirms consent and Do Not Disturb status when starting (we do not check DND ourselves). Not built: retries for unanswered calls, 140-series/DLT checks, webhooks, recordings.
- Untested against the real services: Edesy (only a fake server), and the Gemini/OpenAI/Claude calls (no keys here). Model names are in `voice.rs` `ask_model`.
- Calls are "coming soon" (2026-11-28): the Calls and AI agents pages show a placeholder and the sidebar marks them Soon. The Edesy voice code (`edesy.rs`, `voice.rs`, migration 012) stays in the repo but is off, because `EDESY_API_KEY` is empty and creating a call campaign is refused. Settings no longer shows calling rules. Plan for our own calling (customers add their own SIP trunk, verify the number by a one-time code) is in the chat history, not built.
- Free credits: a person's first workspace gets `WELCOME_CREDITS_PAISE` (default 1000 = ₹10, enough for 100 WhatsApp messages at the placeholder 10 paise) once, recorded as a top-up with reference `welcome:<org id>`. Later workspaces get nothing. Set it to 0 to switch it off. Existing workspaces were not given any; use the admin page to add credits.
