# Campaign engine v2 and design pass: plan

Status: plan only, nothing here is built yet. Written 2026-11-28 after reading current vendor and developer write-ups (links at the end). Where sources were thin or sold something, that is said.

## 0. Ground rules

1. **No promise of "unbannable".** Every source agrees WhatsApp's terms forbid bulk and automated use of the consumer app, and that bans depend mostly on who gets the message (strangers who report it) and how fast, not on a magic number. Our job is to lower risk and say so plainly in the UI, never to hide it.
2. **Safe is the default, riskier is allowed but labelled.** Faster settings are one click away, each with a plain warning.
3. **Everything durable lives in Postgres.** Pacing, retries, schedules and flow state are rows with timestamps, so a restart of the engine loses nothing and never double-sends.
4. **Charge only for what was sent.** Retries and failures never cost credits twice.

## 1. Retry mechanism (the foundation, build first)

### 1.1 Why it is needed now
Today a failed message is final. A network blip, a number that dropped for a minute, and a number that is not on WhatsApp are all treated the same.

### 1.2 Error classes

| Class | Examples | What happens |
|---|---|---|
| Permanent | Not on WhatsApp, invalid number, person opted out, number blocked us | Never retried. Shown as "Can't deliver" with the reason. |
| Transient | Timeout, connection reset, server error, send rejected for a moment | Retried automatically (if chosen) with backoff. |
| Account problem | Number disconnected, logged out, rate-limit signal from WhatsApp | **Not an attempt.** Campaign pauses for that number, recipients wait, others may be handed to another number (section 2). |
| Unknown | Anything we cannot classify | Retried once, then treated as permanent. |

### 1.3 Policy chosen at campaign setup
Two choices, asked in the wizard in plain words:

- **Retry failed messages for me** (default): up to 3 more tries, waiting about 15 minutes, then 2 hours, then 12 hours, each with random jitter of up to 50 percent so retries do not bunch up. Retries only happen inside the sending window and obey the same pacing. Stored as `retry = {mode:"auto", max_attempts:3, delays_min:[15,120,720], jitter:0.5}`.
- **I will retry them myself**: failed people are listed with reasons and a "Retry failed" button on the campaign page. The button lets you choose which reasons to retry ("only timeouts", "everything except not-on-WhatsApp").

Full jitter plus a cap and retrying only transient errors is the pattern the cited sources agree on.

### 1.4 Never double-send
- Each attempt is a row (`campaign_recipient_attempts`) with a key `(campaign_id, contact_id, attempt_no)`. The send claims the row first, so two engine loops cannot both send it.
- If the engine dies after WhatsApp accepted a message but before we wrote "sent", the attempt is stuck in `sending`. On restart those become **uncertain**, not "failed". Auto-retry skips uncertain ones. The campaign page shows "May have been sent (3)" with a manual "Send anyway" choice. A duplicate message to a customer is worse than a missed one.

### 1.5 Where failures go
No silent dead letter. Final failures show on the campaign page, in the Home "needs attention" list, and in a weekly count on Reports. Each keeps its full attempt history (time, number used, error).

### 1.6 Data
`campaign_recipients` gains `attempts int`, `next_attempt_at timestamptz`, `error_kind text` (permanent, transient, account, unknown, uncertain), `account_id uuid`. New table `campaign_recipient_attempts(id, campaign_id, contact_id, attempt_no, account_id, status, error, started_at, finished_at, wa_message_id)`.

### 1.7 Tests
Permanent errors never retry; transient retry on schedule; kill the engine mid-send then restart and confirm no duplicate and the row is "uncertain"; retries stay inside the window; credits are charged once per message that actually went out.

## 2. Several WhatsApp numbers with load spread

### 2.1 What it does and the honest caveat
Pick two or more connected numbers in the campaign. Each number sends fewer messages, its own daily cap and warm-up still apply, and if one drops the others carry on. This lowers the volume on any single number. **It does not make cold messaging safe**: sources say rotating numbers to get round limits is itself a red flag, and that the same text sent from several numbers to strangers still gets reported. The UI will say this next to the control and will recommend sending to people who agreed to hear from you.

### 2.2 Distribution choices
1. **Spread evenly** (default): next message goes to the number with the most room left today and the best health.
2. **Fill one, then the next**: use the first number up to its cap before touching the second.
3. **Keep each person with their usual number**: if a contact already has a chat on a number, use it (conversation continuity, and fewer "who is this" reports). Others are spread evenly.

### 2.3 Rules
- A number is never used past its own daily cap or outside its warm-up ramp.
- Each recipient is assigned a number when the campaign starts (`campaign_recipients.account_id`), and reassigned if that number disconnects for more than a few minutes.
- **Number health**: each number tracks failures and replies for its last 50 sends. A failure rate above 30 percent pauses that number for the campaign and tells the owner. Health score on Settings is computed from the same data.
- Each number can run its own pacing preset (section 3) so a newer number can be slower.

### 2.4 UI
In the wizard's last step: a list of connected numbers as checkboxes, each showing today's remaining sends and health. Under it, the three distribution choices as a segmented control, and a one-line note about risk.

## 3. Pacing: batches, gaps and presets

### 3.1 Presets (all editable)
| Preset | Behaviour | Label shown |
|---|---|---|
| **Safe** (default) | 20 to 60 seconds between messages, a 2 to 5 minute rest every 20 | Recommended |
| **In batches** | e.g. 100 messages, then wait 30 minutes, repeat | Good for big lists |
| **Spread over a window** | Spread evenly between a start and end time (e.g. 10:00 to 18:00) | Looks most natural |
| **Quick** | 5 to 15 seconds between messages, rest every 50 | "Faster, but WhatsApp is more likely to flag this" |
| **Custom** | Your own batch size, gap and per-message delay | Shows a live risk note |

Setting a value below the Safe floor shows an inline warning in plain words ("Sending this fast raises the chance WhatsApp blocks your number") and requires ticking "I understand" once per campaign. The limits the server enforces never go below a hard floor (3 seconds between messages) so a bug in the UI cannot create a flood.

### 3.2 Pacing timeline (the distinctive part of this screen)
A real strip drawn from the settings: batch 1 now, a gap bar of 30 minutes, batch 2, and so on, with the expected finish time ("about 4 hours 20 minutes") and credit cost. It updates as the user changes values. It doubles as the explanation of why slow is safe, and nothing generic shows this.

### 3.3 Data and engine
`campaigns.pacing = {preset, per_message_secs:[min,max], batch_size, batch_gap_min, rest_every, rest_secs:[min,max]}`. Batch progress is stored on the campaign (`stats.batch_sent`, `stats.resume_at`) so a restart resumes inside the same gap. The engine no longer sleeps in memory: it sets `next_send_at` and the 2-second loop picks the campaign up when due.

## 4. Sending window and scheduling

- **Start**: now, or a date and time in IST.
- **Window**: send only between two times on chosen days (default 10:00 to 20:00, every day). Outside the window the campaign shows "Paused until tomorrow 10:00" and continues by itself. This also respects people's hours.
- Status `scheduled` before the start. Credits are **held when scheduling** so a scheduled campaign cannot fail for money at 3 AM, and released if cancelled.
- `campaigns.schedule = {start_at, timezone:"Asia/Kolkata", window:{days:[1..7], from:"10:00", to:"20:00"}}`.
- The engine finds due campaigns with `status='scheduled' and start_at <= now()`. No external cron is needed (see section 9).

## 5. Clone campaigns

"Duplicate" on the list and the detail page. Choices on duplicate:

1. Same audience, new draft (default).
2. Only people it **failed** for.
3. Only people it was **not sent** to.
4. Only people who **did not reply**.

Copies message, numbers, pacing, retry policy and variants; name becomes "Name (copy)"; opens as a draft in the wizard at the review step. Stores `parent_campaign_id` so the detail page can link "Follow-up to Diwali offer".

## 6. A/B message testing

- Up to 3 variants (A, B, C). Each is a full message and can use variables and wording choices.
- **Split**: even by default (50/50). Option **test then send winner**: send variants to a test group (default 20 percent of the list, split evenly), wait a chosen time (default 24 hours), then send the chosen winner to the rest.
- **What is measured**: replies within the wait time (the signal we can see reliably), plus delivered and read where WhatsApp reports them. Click rate only if we add link tracking later.
- **The user picks the winner, not us.** The cited sources warn against auto-deploying winners, and tell us small lists rarely reach significance. We show each variant's reply rate with a plain note: "Too few people to be sure" when a group has under 500 people (a rule of thumb from the sources), and never call a winner "proven" below that. For small audiences we suggest running the same test across several campaigns.
- Assignment is random but fixed per person (stored in `campaign_recipients.variant`) so retries and clones keep the same variant. One person never receives two variants of the same test.
- UI: variants as tabs in the message step with a side-by-side preview; results card on the detail page; a "Send winner to the rest" action that creates the follow-on send.

## 7. Placeholders when a name is missing

- Existing syntax stays: `{name:there}` uses "there" when the name is empty.
- New campaign-level default: "If a contact has no name, say: [there]" applied to any `{name}` written without its own fallback. Pre-filled with "there" (Hinglish: "ji" is offered as an alternative).
- Before starting, a check lists every variable used and how many people lack it: "12 of 480 people have no name, we will say 'there'. 3 have no city, **the message would show a gap**: set a fallback or skip them." The wizard blocks launch only when a variable without any fallback would render empty.
- Preview shows two examples: a person with a name and one without.

## 8. Workflows (flow builder, n8n style)

### 8.1 How it relates to what exists
Today "Automations" are a straight list of steps for one person. Flows replace that with a graph and also cover campaign-level sequences. Existing automations migrate automatically into one-lane flows.

### 8.2 Building blocks
- **Triggers**: someone writes a word, new contact, tag added, a date and time, a repeating schedule, a campaign finished, a person replied to a campaign.
- **Actions**: send a message, add a contact to a campaign, add or remove a tag, notify the team, update a field.
- **Control**: wait (a duration, until a date and time, or until they reply), condition (replied, has tag, field equals), A/B split, end.
- **Campaign nodes** work on a group of people, others work on one person. A flow can mix them: "Campaign 1 to the Diwali list, wait 2 days, send Campaign 2 only to people who did not reply".

### 8.3 Engine
Each contact moving through a flow is a **run** with a pointer to the current node. Rows: `flows`, `flow_versions` (published snapshots), `flow_runs(id, flow_id, version, contact_id, node_id, status, wake_at, context)`, `flow_run_events` (what happened at each node, shown in the run log). The engine loop moves runs whose `wake_at` has passed. Each step is idempotent. Safety: a run may take at most 200 steps, a loop must contain a wait of at least one hour, opted-out people stop the run, and editing a flow creates a new version without disturbing runs already in progress.

### 8.4 Builder UI
React Flow (`@xyflow/react`) with our own node design, Dagre for "tidy up" layout, a right-hand panel to edit the selected node, undo and redo, and a validation list ("this branch has no end"). Sources describe React Flow's free core as enough for this; its Pro examples (undo/redo, draggable edges) are reference only and have licence terms to check before copying. Includes **Test with my number** and a **dry run** that highlights the path a sample contact would take without sending anything.

## 9. GitHub Actions: what to use it for, and what not

**Not for the scheduler that sends messages.** Sources report scheduled workflows start 5 to 30 minutes late at busy times, can be dropped under load, cannot run more often than every 5 minutes, and are switched off after 60 days without repository activity. None of that is acceptable for "send at 10:00". The engine's own 2-second loop reading due times from Postgres is the scheduler (sections 3 and 4).

**Use it for:**
1. **CI on every push and pull request**: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` with Postgres and Valkey services, web typecheck, tests, build, the impeccable design scan, and a Docker build.
2. **Watchdog every 15 minutes** (late runs are fine here): call `/health`, then an admin-only `/admin/health` that reports "engine heartbeat age", "campaigns stuck running with no sends for 30 minutes", and "numbers disconnected". Open or update a GitHub issue and message the owner when something is wrong. Also run once a week by hand-triggered `workflow_dispatch` so the repo is never idle for 60 days.
3. **Nightly checks**: migration drift (files vs the live database), and dependency audit.
4. **Fallback kick** (optional): if the heartbeat is stale, the watchdog calls a protected endpoint that nudges the engine. It never sends messages itself.

Needs: a remote repository (this one is local only), the API reachable from the internet (not the case on a laptop), secrets stored in GitHub, and an `ENGINE_HEARTBEAT` row the engine updates every 10 seconds.

## 10. Design pass: make it feel built, not generated

### 10.1 What the research said
- Linear is the usual reference: dense but calm, about 13px text on a 4px grid, low-contrast borders, keyboard-first. One source warns that density is not cramming, and to copy a detail only if it solves a real problem here.
- "Color means something" (Vercel's monochrome idea): colour only for state. Our green is already limited to action and success.
- Attio-style tables: right-aligned numbers, saved views, inline editing.
The sources on Attio and Resend were thin and partly mixed up, so these are directions, not measurements.

### 10.2 Moves specific to this product
1. **The pacing timeline** from 3.2, a real visual no template has.
2. **Numbers set in tabular figures everywhere** (counts, money, times) and a mono face for ids and phone numbers, so columns read like a ledger.
3. **Tighter, quieter tables**: 36px rows, 13px text, hairline borders, header row in small caps tone, status as a small dot plus word (drop the tinted pills, which are the most "default" thing on screen).
4. **Radius 6px** and one border weight; no soft shadows except popovers.
5. **Saved views and filter chips** on Contacts, Campaigns and Inbox (Mine, Unassigned, Failed, No reply).
6. **Keyboard**: `g` then `i` for inbox, `j/k` through chats, `e` to edit, `/` to search. Shown in the Ctrl K palette.
7. **No `confirm()` boxes**: inline confirm buttons and an "Undo" toast for deletes and stops.
8. **Empty states that teach with a real example** (a sample row, a sample message), not an icon in a box.
9. **Hindi done properly**: Devanagari sizes and line heights tuned, a sample Hinglish message in every message editor.
10. **Skeletons shaped like the real rows**, not spinners.

### 10.3 How I will check it
Before building, run the impeccable critique on the current screens to list what still reads as default, then apply layout, typeset and polish passes after each feature, and the design scan plus a screenshot review at desktop and phone width. The Web Interface Guidelines review runs at the end of each phase.

## 11. Build order

| Phase | Contents | Why this order |
|---|---|---|
| 1 | Retry engine and error classes, attempts table, uncertain state, manual "Retry failed", tests | Everything else sends through it |
| 2 | Pacing presets, batch gaps, pacing timeline, sending window and scheduling, credit hold on schedule | Needs durable timers, which phase 1 introduces |
| 3 | Multiple numbers, distribution choices, number health and auto-pause, failover | Needs per-recipient attempts and timers |
| 4 | Clone, name fallback, variable check, A/B variants and results | Mostly campaign-level, builds on 1 to 3 |
| 5 | Flow builder and engine, migration of old automations | Largest piece, uses everything above |
| 6 | GitHub Actions CI, watchdog, nightly checks, `/admin/health` | Needs a remote and a deployed API |
| Running | Design pass items from 10.2, applied to each phase as it lands | Keeps the look consistent |

Rough size: phases 1 to 4 are a few focused days each; phase 5 is the largest, about the size of everything built so far on the web side.

## 12. Decisions I need from you

1. **Multi-number default**: spread evenly (my pick), or fill one first?
2. **A/B winner**: manual pick only (my pick, per the research), or also offer auto-pick for large lists?
3. **Quick preset**: allow it at all, or keep the slowest allowed floor at 10 seconds?
4. **Sending window default**: 10:00 to 20:00 IST every day, or tighter?
5. **GitHub**: will this repository get a remote on GitHub, and will the API be hosted somewhere reachable? Phase 6 depends on it.

## Sources read

- WhatsApp ban risk and limits: [Spoki on official vs unofficial tools](https://spoki.com/en/blog/official-whatsapp-business-api-vs-unofficial-tools-the-risk), [DEV: compliance-first bulk sending](https://dev.to/dipbhi/how-to-send-bulk-whatsapp-messages-without-getting-banned-the-compliance-first-approach-48na), [MyOperator](https://myoperator.com/blog/how-to-send-bulk-whatsapp-messages-without-getting-banned), [Whapi](https://whapi.cloud/blog/how-to-avoid-whatsapp-ban-2026). Mostly vendors selling the official API, so read their risk claims with that in mind.
- Retries: [AWS Builders' Library on retries and jitter](https://aws.amazon.com/builders-library/timeouts-retries-and-backoff-with-jitter) (found only through secondary summaries), [Hookdeck retry practices](https://hookdeck.com/webhooks/guides/webhook-retry-best-practices), [DEV: idempotent consumers](https://dev.to/beefedai/idempotent-consumers-robust-retry-strategies-2a3c).
- Flow builder: [xyflow on GitHub](https://github.com/xyflow/xyflow), [React Flow docs](https://reactflow.dev/llms-full.txt), [Dagre layout notes](https://tessl.io/registry/gedsys/react-flow-usage/files/rules/layout-auto-dagre.md).
- GitHub Actions schedules: [DEV on limitations](https://dev.to/ksivamuthu/github-actions-scheduled-workflows-understanding-the-limitations-and-possible-solutions-5hm5), [Hackernoon on silent disappearance](https://hackernoon.com/your-github-actions-cron-job-can-disappear-without-failing), [cronuru guide](https://cronuru.com/guides/github-actions-scheduled-workflows). Not confirmed against GitHub's own docs; check the 5-minute minimum and 60-day rule there before relying on them.
- A/B testing: [HubSpot sample size guide](https://blog.hubspot.com/marketing/email-a-b-test-sample-size-testing-time), [Customer.io conclusive results](https://docs.customer.io/conclusive-ab-results), [Dynamic Yield on email A/B testing](https://www.mastercard.com/global/en/business/consumer-acquisition-and-engagement/personalization/dynamic-yield/learning-paths/cro-growth-marketing/right-way-wrong-way-email-ab-testing.html).
- Design: [The Linear aesthetic, decoded](https://www.buildmvpfast.com/blog/linear-aesthetic-tokens-density-keyboard-first-ux-2026), [Linear on its design refresh](https://linear.app/blog/behind-the-latest-design-refresh), [saasframe on dashboard patterns](https://www.saasframe.io/blog/the-anatomy-of-high-performance-saas-dashboard-design-2026-trends-patterns).
