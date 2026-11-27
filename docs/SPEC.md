# Jinz: Product, Architecture, UX and Build Spec

> WhatsApp automation (QR connect) + AI and human phone calling for Indian marketers.
> Rust backend · React (TanStack + shadcn) frontend · Supabase · BullMQ.
>
> **This document is the single source of truth for building Jinz.** It is written so that an AI coding agent (Claude Sonnet) can build the product phase by phase using the prompts in §16. Read §0 first.

---

## Table of contents

0. [How to use this document (read first)](#0-how-to-use-this-document-read-first)
1. [Product summary](#1-product-summary)
2. [Locked decisions](#2-locked-decisions)
3. [Feature list (MVP → later)](#3-feature-list)
4. [System architecture](#4-system-architecture)
5. [Repository layout](#5-repository-layout)
6. [Data model (Supabase Postgres)](#6-data-model-supabase-postgres)
7. [WhatsApp engine](#7-whatsapp-engine)
8. [Queues (BullMQ)](#8-queues-bullmq)
9. [Telephony and voice pipeline](#9-telephony-and-voice-pipeline)
10. [Speech: TTS engines, voices, clips](#10-speech-tts-engines-voices-and-clips)
11. [AI agents and BYOK](#11-ai-agents-and-byok)
12. [Compliance (India)](#12-compliance-india)
13. [Credits and billing](#13-credits-and-billing)
14. [UX and UI design system](#14-ux-and-ui-design-system)
15. [Screen-by-screen spec](#15-screen-by-screen-spec)
16. [Build prompts for Sonnet (phase by phase)](#16-build-prompts-for-sonnet)
17. [Runtime AI prompts (used inside the product)](#17-runtime-ai-prompts)
18. [Definition of done and verification](#18-definition-of-done-and-verification)
19. [Open items to verify before launch](#19-open-items-to-verify-before-launch)

---

## 0. How to use this document (read first)

**For the human:** paste the **Master prompt** (§16.0) into a new Sonnet session, then paste one phase prompt at a time (§16.1 onwards). Review and merge each phase before starting the next. Each phase is sized to be finished and verified in one session.

**For the AI agent building this:**

1. Read `PRODUCT.md` and this whole file once before Phase 0. After that, re-read only the sections a phase prompt names.
2. **Build only what the current phase asks.** Do not scaffold future phases, add speculative abstractions, or "improve" earlier phases unless the prompt says so.
3. Anything marked **⚠ VERIFY** is a fact I could not confirm from primary sources. Before writing code that depends on it, check the official docs. If reality differs, follow reality, then update this file in the same change and say so in your summary.
4. Never hardcode secrets. Never log API keys, OTPs, session keys, or full phone numbers (mask as `+91 98•••••210`).
5. Each phase ends with its **Acceptance checks**. Run them. Report what passed, what failed, and what you could not verify. Do not claim a check passed without running it.
6. When this spec is ambiguous, pick the simplest option that satisfies the user-facing behaviour, write the assumption in `docs/DECISIONS.md`, and continue.

---

## 1. Product summary

| | |
|---|---|
| **Who** | Non-technical marketers at Indian SMBs and agencies (see `PRODUCT.md`). |
| **What** | Connect WhatsApp by QR → broadcasts, auto-replies, team inbox. Make/receive normal phone calls → human in browser or AI agent. Recording, transcripts, summaries, WhatsApp follow-ups. |
| **Why us** | Cheapest (BYOK LLM + Indian carrier + Sarvam/free voices), WhatsApp + calls in one campaign, Ads-Manager-familiar UX. |
| **Market** | India only. Hindi, English, Hinglish at launch. |
| **Model** | Multi-tenant SaaS. Prepaid INR credits for platform-paid usage (phone minutes, Sarvam speech, storage). LLM usage is BYOK (tenant pays their provider). |

### Glossary (UI words vs internal words)

The UI must use the **left column only**. Internal names stay in code.

| UI word (what marketers see) | Internal term | Never show |
|---|---|---|
| WhatsApp number | `wa_account` / session | session, device, pairing, JID |
| Connect | QR pairing | pair, link device |
| Phone number | `phone_number` (carrier DID) | DID, CLI, trunk |
| Contacts | `contacts` | leads table, records |
| Audience | `audiences` (saved filter or static list) | segment, query |
| Campaign | `campaigns` | job, batch |
| Automation | `automations` (flows) | workflow engine, trigger graph |
| AI agent | `agents` | brain, LLM, pipeline |
| Voice | `voices` (TTS engine + voice id) | TTS, synthesis engine |
| Audio clip | `audio_clips` (uploaded MP3) | asset, media blob |
| Credits | `credit_ledger` balance | wallet ledger |
| AI keys | `provider_keys` | BYOK, secrets |

---

## 2. Locked decisions

These were decided with the product owner. Do not change them without asking.

| # | Decision | Why |
|---|---|---|
| D1 | WhatsApp is **QR connect only** (unofficial WhatsApp Web multi-device protocol) using the Rust crate [`whatsapp-rust`](https://docs.rs/crate/whatsapp-rust/latest). No WhatsApp Cloud API, no WhatsApp calling. | Product owner's choice; cheapest; works with any number. Ban risk is accepted and mitigated (§7.5). |
| D2 | Calls are **normal phone calls (PSTN), India only**, through an Indian licensed cloud-telephony provider behind a `Carrier` trait. Start with **Plivo** (published INR rates); **Exotel** as second adapter. | International carriers (Telnyx/Twilio) are expensive or unsuitable for +91 termination and CLI rules. |
| D3 | Backend in **Rust** (axum, tokio, sqlx). Exception allowed: the free TTS model server may be Python if the chosen model only ships PyTorch weights (§10.3). | Product owner's choice. |
| D4 | Queues: **BullMQ** on Redis 6.2+ / Valkey via the official Rust crate `bullmq-official` (imported as `bullmq`). It uses the same Lua scripts as Node BullMQ, so a Node bull-board sidecar can show queues. | Product owner asked for BullMQ; official Rust port exists ([announcement](https://bullmq.io/news/260712/rust-release/)). ⚠ VERIFY crate maturity in Phase 2 with a spike. |
| D5 | Frontend: **React 19 + Vite + TypeScript (strict)**, **TanStack Router (file-based), Query, Table, Virtual, Form**, **shadcn/ui** on **Tailwind v4** (`tw-animate-css`, OKLCH tokens). Plain SPA, no TanStack Start / SSR. | Product owner asked for TanStack; Rust owns the server. |
| D6 | **Supabase**: Postgres (+ RLS), Auth (email OTP + Google), Realtime (Broadcast, private channels). Region: Mumbai (ap-south-1). ⚠ VERIFY region availability. | Product owner's choice. |
| D7 | Object storage: **Supabase Storage** (private buckets, S3-compatible API) for recordings, clips, media, TTS cache. | One vendor fewer; same S3 API, so we can move to Supabase Storage later if egress cost matters. |
| D8 | Hosting: Mumbai region VMs (AWS ap-south-1, DigitalOcean BLR, or E2E Networks). Docker Compose first, no Kubernetes. | Voice latency + data residency + cost. |
| D9 | AI agent mode is **BYOK**: Gemini, Claude, OpenAI. Two brain modes: **speech-to-speech** (Gemini Live, OpenAI Realtime) and **cascaded** (STT → LLM → TTS). Claude is cascaded only. | Product owner's choice; Claude has no native speech I/O. |
| D10 | Speech options: **Sarvam TTS** (paid, best Indic quality), **Free voice** (self-hosted open-source TTS on our server), **Browser voice** (Web Speech API, **preview only, never on live calls**), **Audio clip** (uploaded MP3, played as-is). STT: Sarvam. | Product owner's choice. Browser speech audio cannot be routed into a server-side phone call. |
| D11 | Billing: **prepaid INR credits** via Razorpay, 18% GST. Platform holds carrier account. | Product owner's choice. |
| D12 | AI calling launches **inbound first**; outbound AI campaigns ship behind the compliance module (§12). Human outbound calls are available from launch. | Lowest regulatory risk. |
| D13 | Frontend talks to the **Rust API only** for data. Supabase JS is used only for Auth and Realtime subscriptions. | One authority for business rules; RLS is a second line of defence. |

---

## 3. Feature list

Priority: **P0** = MVP (first paying customer), **P1** = v1, **P2** = later.

### 3.1 Workspace and onboarding
- P0 Sign up / log in (email OTP, Google). Create workspace (name, industry, team size).
- P0 Roles: **Owner**, **Admin**, **Marketer**, **Agent** (inbox + calls only). Invite by email.
- P0 **Setup checklist** on Home: Connect WhatsApp → Import contacts → Add AI key (optional) → Buy credits → Launch first campaign. Each step deep-links and ticks itself.
- P1 Workspace switcher (agencies with multiple clients).

### 3.2 WhatsApp numbers
- P0 Connect by QR (live-refreshing QR, step-by-step phone instructions with illustrations). Also **pair with phone-number code** (if `whatsapp-rust` supports it ⚠ VERIFY).
- P0 Status per number: Connected / Reconnecting / Logged out / Banned-suspected, with plain-language fix steps.
- P0 **Sending speed preset** per number: Safe (default) / Normal / Fast (risky, needs confirmation). **Warm-up** for new numbers (daily cap ramps up).
- P0 Health score (0–100) from disconnects, failure rate, block signals, reply rate.
- P1 Number profile (name, photo, about) editing; multiple numbers per campaign (rotation).

### 3.3 Contacts and audiences
- P0 Import CSV/XLSX with column mapping, phone normalisation to E.164 (+91), duplicate merge, consent source column.
- P0 Fields: name, phone, email, tags, custom fields (text/number/date/select), consent (WhatsApp, calls), DND status, owner.
- P0 Contact timeline: messages, calls (with recording + transcript), notes, campaign events.
- P0 **Audiences**: saved filters (tags, fields, last activity, campaign response) or static lists. Live count + "reachable" count (has consent, not DND, not opted out).
- P0 Global **Do-not-contact** list (opt-outs from WhatsApp "STOP" and call intent).
- P1 Lead forms webhook (Facebook Lead Ads, Google Forms, website) → contact + trigger automation.

### 3.4 Inbox (team)
- P0 Unified list of WhatsApp conversations across numbers; filters (Mine, Unassigned, All, Number, Tag); search.
- P0 Chat view: text, images, documents, voice notes (play), reply, quick replies (`/` shortcut), internal notes, assign, close.
- P0 Contact side panel: details, tags, timeline, "Call now" button.
- P1 AI suggested reply (BYOK), auto-translate Hindi ↔ English.

### 3.5 Campaigns (Ads-Manager model)
Three levels, like Ads Manager: **Campaign** (goal) → **Audience & schedule** → **Content** (message or call script/agent).

Goals (P0 unless marked):
- **WhatsApp broadcast**: text / image / document / voice note (from Audio clip), personalisation variables, spintax variations, one or more WhatsApp numbers.
- **AI call campaign** (P1, behind compliance): AI agent calls each contact; outcomes stored; optional WhatsApp follow-up.
- **Voice broadcast** (P1, behind compliance): play an Audio clip or TTS message, optional "press 1" capture.
- **Human call list** (P0): queue of contacts assigned to agents with a power-dialer view.
- P0 Scheduling: start now / at time; sending window (default 10:00–19:00 IST); pause/resume; stop.
- P0 **Cost estimate** before launch (credits) and **review checklist** (errors block launch, warnings don't).
- P0 Results: sent, delivered, read, replied, failed (WhatsApp); attempted, connected, avg duration, outcomes (calls); cost.
- P1 A/B variants for message content.

### 3.6 Automations
- P0 Triggers: keyword received, any first message, contact added to audience/tag, call ended with outcome X, missed call, form submitted (P1), schedule.
- P0 Actions: send WhatsApp message/clip, wait, add/remove tag, assign to agent, update field, start AI call (P1), notify team, webhook (P1).
- P0 Conditions: if field/tag/reply contains.
- P0 Builder is a **vertical step list** (not a free canvas): Trigger → steps → branches as indented blocks. Templates gallery ("Welcome new leads", "Missed call → WhatsApp", "Call no-answer → WhatsApp follow-up").
- P1 AI auto-reply step (BYOK LLM with knowledge text) on WhatsApp, with hand-off to human.

### 3.7 Calls
- P0 Buy/assign Indian phone numbers (via carrier API, KYC handled per carrier ⚠ VERIFY flow).
- P0 **Browser dialer** for agents (WebRTC via carrier browser SDK): dial, mute, hold, transfer, notes, disposition.
- P0 Inbound routing per number: to AI agent, to agent group (ring all / round robin), to voicemail, by business hours.
- P0 Call log with filters; recording player with waveform; transcript (speaker-labelled); AI summary; disposition; "Send WhatsApp follow-up" button.
- P0 Recording consent notice (auto-played clip or TTS line) on recorded calls.
- P1 Missed-call → WhatsApp automation trigger.

### 3.8 AI agents
- P0 Create from template (Receptionist, Lead qualifier, Appointment booker, Payment reminder, Feedback survey) or blank.
- P0 Settings in plain language: Name, Language (Hindi/English/Hinglish), Greeting, "What should the agent do?" (instructions), "What should it know?" (knowledge text/FAQ), "Information to collect" (fields → saved on contact), "When to hand over to a human", "How to end the call".
- P0 Brain: provider (Gemini / Claude / OpenAI) + model + mode (Natural voice = speech-to-speech; Custom voice = cascaded). Voice picker (§10). Greeting can be an Audio clip.
- P0 **Test**: "Talk in browser" (mic, uses the same server pipeline over WebRTC/WebSocket) and "Call my phone".
- P0 Tools the agent can use: end call, transfer to human, save field, schedule callback, send WhatsApp message (template), book slot (P1, Google Calendar).
- P0 Guardrails: max call length, max silence, profanity/abuse → end politely, always disclose it is an AI assistant.

### 3.9 Library
- P0 **Voices**: browse and preview (Sarvam voices, Free voices, Browser voices for preview), set workspace default.
- P0 **Audio clips**: upload MP3/WAV/M4A (≤10 MB, ≤5 min), auto-normalise loudness, convert to call format (8 kHz μ-law) and WhatsApp voice-note format (OGG/Opus ⚠ VERIFY WA requirement), rename, preview, see where used.
- P0 **Message templates** (saved WhatsApp messages with variables).

### 3.10 Reports
- P0 Home dashboard: messages sent, replies, calls, minutes, connected rate, credits used (date range).
- P0 Campaign report and agent (human + AI) report; CSV export.
- P1 Breakdown by number, agent, day, outcome (Ads-Manager "Breakdown" menu).

### 3.11 Settings
- P0 WhatsApp numbers, Phone numbers, **AI keys** (add/test/remove per provider), Team, **Billing & credits**, **Compliance** (business details, DLT IDs, calling hours, consent policy), Notifications.
- P1 Developers: API keys (workspace), outgoing webhooks, API docs.

---

## 4. System architecture

```
                         ┌───────────────────────────────────────────┐
  Browser (React SPA)    │ TanStack Router/Query/Table/Virtual/Form  │
                         │ shadcn/ui · Supabase JS (Auth, Realtime)  │
                         └──────┬─────────────────────┬──────────────┘
                     REST (JSON)│                     │ WebSocket: QR stream, agent test, live call
                                ▼                     ▼
┌─────────────────────────────────────────────────────────────────────────┐
│  apps/api  (axum)                                                        │
│  auth (Supabase JWT) · tenant scoping · REST · carrier & Razorpay webhooks│
│  OpenAPI (utoipa) → TS client                                            │
└──────┬───────────────┬──────────────────────┬────────────────────────────┘
       │ sqlx          │ BullMQ (add jobs)     │ Realtime Broadcast (server → org channel)
       ▼               ▼                       ▼
┌────────────┐  ┌──────────────┐   ┌────────────────────────┐
│ Supabase   │  │ Redis/Valkey │   │ Supabase Realtime      │
│ Postgres   │  │ BullMQ queues│   └────────────────────────┘
└────────────┘  └──┬───────┬───┘
                   │       │
     ┌─────────────┘       └──────────────┐
     ▼                                    ▼
┌──────────────────────┐        ┌──────────────────────────────────────┐
│ apps/wa-engine       │        │ apps/worker                           │
│ whatsapp-rust clients│        │ campaigns, automations, imports,      │
│ 1 owner per account  │        │ media, transcripts, summaries,        │
│ (Redis lease)        │        │ billing settle, webhooks out          │
└──────────────────────┘        └──────────────────────────────────────┘
┌──────────────────────────────────────────────────────────────────────┐
│ apps/voice-gateway                                                     │
│ carrier webhooks (call control) + media WebSocket (bidirectional)      │
│ audio DSP (μ-law ⇄ PCM16, resample), VAD, barge-in                     │
│ Brain: S2S (Gemini Live / OpenAI Realtime) or Cascaded (Sarvam STT →   │
│        LLM stream → TTS engine) · recorder → Supabase Storage                        │
└────────────┬─────────────────────────────────────┬───────────────────┘
             ▼                                     ▼
   Carrier (Plivo / Exotel)              services/tts-free (open-source TTS)
                                         Sarvam API (STT/TTS) · BYOK LLM APIs
```

### 4.1 Process responsibilities

| Process | Owns | Scales by |
|---|---|---|
| `api` | All REST, auth, validation, webhooks in, job enqueue | Stateless, N replicas |
| `wa-engine` | Live WhatsApp sockets; inbound events; executing sends | Shard accounts across instances via Redis lease |
| `worker` | All BullMQ consumers except WA send and live voice | Stateless, N replicas, per-queue concurrency |
| `voice-gateway` | Live calls: media, brain, recording | Calls per instance (~50–100 concurrent, ⚠ measure) |
| `tts-free` | Free TTS synthesis | CPU/GPU box; internal only |

### 4.2 Realtime strategy
- Server → client updates (new message, call status, campaign progress, WA number status) are published by Rust to **Supabase Realtime Broadcast** on private channel `org:{org_id}` with event names like `inbox.message`, `call.updated`, `campaign.progress`, `wa.status`. ⚠ VERIFY server-side broadcast REST endpoint and private-channel RLS on `realtime.messages`.
- Client handler updates the TanStack Query cache with `queryClient.setQueryData` (append message) or `invalidateQueries` (counts). Never refetch a whole list per event.
- QR codes and live call/agent-test audio use a **direct WebSocket to Rust** (low latency, high frequency).

### 4.3 Security baseline
- Supabase JWT verified in Rust (JWKS). Every query scoped by `org_id`; RLS enabled on all tables as defence in depth.
- Secrets encrypted with **envelope encryption**: per-org data key (AES-256-GCM) wrapped by a master key from env/KMS. Applies to provider keys, WA session keys, carrier sub-account creds.
- Webhooks verified (carrier signature, Razorpay signature). Idempotency keys on all webhook handlers.
- Rate limits per org and per IP on auth-adjacent endpoints.
- Audit log table for sensitive actions (keys added, number connected, campaign launched, export).

---

## 5. Repository layout

```
jinz/
├── PRODUCT.md
├── docs/
│   ├── SPEC.md              ← this file
│   ├── DECISIONS.md         ← assumptions made during build
│   └── DESIGN.md            ← generated in Phase 3 from §14
├── apps/
│   ├── web/                 ← React SPA
│   ├── api/                 ← Rust bin
│   ├── wa-engine/           ← Rust bin
│   ├── worker/              ← Rust bin
│   └── voice-gateway/       ← Rust bin
├── crates/
│   ├── core/        ids (UUIDv7), money (paise i64), errors, time (IST helpers), phone (E.164)
│   ├── db/          sqlx queries + models (migrations live in supabase/)
│   ├── auth/        Supabase JWT verification, role checks
│   ├── crypto/      envelope encryption
│   ├── queue/       BullMQ wrapper: typed job enums, queue names, producers
│   ├── realtime/    Supabase Broadcast publisher
│   ├── wa/          whatsapp-rust adapter, Postgres-backed store, send pacing
│   ├── carrier/     Carrier trait + plivo + exotel
│   ├── audio/       codecs, resampling, VAD, loudness, mixing
│   ├── speech/      STT (Sarvam) + TTS trait (Sarvam, Free, Clip) + cache
│   ├── llm/         BYOK clients: gemini, openai, anthropic (text stream + realtime)
│   ├── agent/       Brain trait, cascaded + S2S runners, tools, prompt builder
│   ├── billing/     rates, ledger, holds, Razorpay
│   └── compliance/  calling hours, DND/consent checks, suppression
├── services/
│   └── tts-free/            ← model server (Rust via sherpa-onnx if possible, else Python)
├── supabase/
│   ├── migrations/
│   └── seed.sql
├── infra/
│   ├── docker-compose.yml   ← valkey, api, wa-engine, worker, voice-gateway, tts-free, bull-board
│   └── Caddyfile
└── Cargo.toml (workspace)
```

### 5.1 Frontend layout (`apps/web`)
```
src/
├── routes/                 TanStack file routes (see §15 route map)
├── components/ui/          shadcn generated (do not edit by hand except tokens)
├── components/app/         app-level composites: DataTable, PageHeader, StatusBadge, PhonePreview, CostEstimate, EmptyState, SetupChecklist, AudioPlayer, VoicePicker
├── features/<module>/      api hooks (queries/mutations), components, schemas per module
├── lib/api/                generated OpenAPI client + fetch wrapper (auth header, error mapping)
├── lib/realtime.ts         org channel subscription → query cache
├── lib/query-keys.ts       single query-key factory
├── lib/format.ts           INR, IST dates, masked phone, durations
└── styles/globals.css      Tailwind v4 + tokens (§14.3)
```

---

## 6. Data model (Supabase Postgres)

Conventions: `id uuid` (v7, generated in Rust), `org_id uuid not null` on every tenant table, `created_at/updated_at timestamptz`, soft delete only where noted. Money in **paise (`bigint`)**. Phone numbers in **E.164 text**. Enums as Postgres enums or `text` + check.

### 6.1 Tables (key columns only)

**Tenancy**
- `orgs` (id, name, industry, timezone default 'Asia/Kolkata', plan, credit_low_threshold_paise, created_by)
- `org_members` (org_id, user_id → auth.users, role enum[owner, admin, marketer, agent], status)
- `invites` (org_id, email, role, token_hash, expires_at)
- `audit_log` (org_id, actor_id, action, target_type, target_id, meta jsonb, ip)

**Secrets**
- `org_keys` (org_id, wrapped_dek bytea, key_version)
- `provider_keys` (org_id, provider enum[gemini, openai, anthropic, sarvam], label, ciphertext bytea, nonce bytea, last4, status enum[valid, invalid, unknown], last_tested_at, models_cache jsonb)

**WhatsApp**
- `wa_accounts` (org_id, display_name, phone_e164, status enum[pending_qr, connected, reconnecting, logged_out, banned_suspected], speed_preset enum[safe, normal, fast], warmup_started_at, daily_cap, health_score smallint, last_seen_at)
- `wa_sessions` (wa_account_id pk, ciphertext bytea, nonce, updated_at) — encrypted Signal/session store blob(s) ⚠ VERIFY whether whatsapp-rust store traits need multiple tables (identities, prekeys, sessions, sender keys, app-state); mirror its schema, encrypting key material columns.
- `wa_daily_counters` (wa_account_id, day date, sent, failed)

**Contacts**
- `contacts` (org_id, name, phone_e164 unique per org, email, tags text[], fields jsonb, wa_consent enum[unknown, opted_in, opted_out], call_consent same, dnd_status enum[unknown, dnd, not_dnd], dnd_checked_at, owner_id, last_activity_at, source)
- `custom_fields` (org_id, key, label, type, options jsonb)
- `audiences` (org_id, name, kind enum[filter, static], filter jsonb, cached_count, cached_reachable, counted_at)
- `audience_members` (audience_id, contact_id) — static only
- `suppression` (org_id, phone_e164, channel enum[wa, call, all], reason, created_at)
- `imports` (org_id, file_key, mapping jsonb, status, totals jsonb, error_report_key)

**Conversations**
- `conversations` (org_id, contact_id, wa_account_id, status enum[open, closed], assignee_id, last_message_at, unread_count)
- `messages` (org_id, conversation_id, direction enum[in, out], wa_message_id, kind enum[text, image, video, audio, document, sticker, location, system], body text, media_key, status enum[queued, sent, delivered, read, failed], error, campaign_id, sent_by enum[user, campaign, automation, agent], created_at) — index (conversation_id, created_at desc)
- `notes` (org_id, contact_id, author_id, body)
- `quick_replies` (org_id, shortcut, body)

**Campaigns and automations**
- `campaigns` (org_id, name, goal enum[wa_broadcast, ai_calls, voice_broadcast, human_calls], status enum[draft, scheduled, running, paused, completed, stopped, failed], audience_id, wa_account_ids uuid[], agent_id, content jsonb, schedule jsonb {start_at, window_start, window_end, days}, estimate_paise, spent_paise, stats jsonb)
- `campaign_recipients` (campaign_id, contact_id, status, attempt, last_error, message_id, call_id, outcome) — unique (campaign_id, contact_id)
- `automations` (org_id, name, status enum[draft, on, off], trigger jsonb, steps jsonb, version)
- `automation_runs` (automation_id, contact_id, status, current_step, next_run_at, context jsonb)
- `message_templates` (org_id, name, body, media_key, variables text[])

**Calls and voice**
- `phone_numbers` (org_id, carrier enum[plivo, exotel], carrier_ref, e164, kind enum[local, tollfree, mobile], monthly_paise, inbound_route jsonb, outbound_cli_allowed bool, dlt_series text, status)
- `calls` (org_id, carrier, carrier_call_id, direction, from_e164, to_e164, contact_id, phone_number_id, handled_by enum[ai, human, voicemail, ivr], agent_id, user_id, campaign_id, status enum[queued, ringing, in_progress, completed, busy, no_answer, failed, canceled], started_at, answered_at, ended_at, duration_sec, recording_key, recording_consent_played bool, transcript jsonb, summary text, outcome text, captured jsonb, cost_paise, llm_usage jsonb)
- `agents` (org_id, name, template, language enum[hi, en, hinglish], greeting jsonb {type: text|clip, text, clip_id}, instructions text, knowledge text, collect_fields jsonb, handoff jsonb, ending jsonb, brain jsonb {provider, model, mode: s2s|cascaded, effort}, voice_id, tools jsonb, limits jsonb {max_minutes, max_silence_sec}, version, status)
- `voices` (id, org_id null = global, engine enum[sarvam, free, browser], external_voice_id, name, language, gender, sample_key, is_default)
- `audio_clips` (org_id, name, original_key, call_key (8k μ-law wav), wa_key (ogg/opus), duration_ms, loudness_lufs, uploaded_by)
- `tts_cache` (hash pk = sha256(engine|voice|lang|text|params), key, format, bytes, last_used_at)

**Billing**
- `credit_ledger` (org_id, entry_type enum[topup, usage, hold, release, refund, adjustment], amount_paise (signed), balance_after_paise, ref_type, ref_id, meta jsonb) — append-only
- `credit_holds` (org_id, ref_type, ref_id, amount_paise, status enum[open, settled, released])
- `rates` (key e.g. 'call.outbound.per_min', 'sarvam.tts.per_10k_chars', unit, price_paise, effective_from)
- `payments` (org_id, razorpay_order_id, razorpay_payment_id, amount_paise, gst_paise, status, invoice_no, invoice_key)

**Compliance**
- `compliance_profiles` (org_id, legal_name, gstin, address, dlt_entity_id, dlt_telemarketer_id, calling_hours jsonb default {start:'09:00', end:'21:00'} ⚠ VERIFY TRAI hours, recording_notice_clip_id, ai_disclosure_text, status enum[incomplete, submitted, approved])
- `consents` (org_id, contact_id, channel, purpose, source, evidence jsonb, captured_at, withdrawn_at)

### 6.2 RLS
- Helper SQL function `is_member(org uuid)` and `has_role(org uuid, roles text[])`.
- Every tenant table: `using (is_member(org_id))`; writes restricted by role where relevant (`agent` role can't edit campaigns/keys/billing).
- `provider_keys.ciphertext`, `wa_sessions`, `org_keys` are **never** selectable by `authenticated` role; only the service role (Rust) reads them.

---

## 7. WhatsApp engine

### 7.1 Library
- `whatsapp-rust` (workspace: `wacore` core + `whatsapp-rust` client; Tokio; QR pairing; E2E 1:1 + groups; media). API changed between 0.1 and 0.6, so **pin an exact version** and wrap it behind `crates/wa` so upgrades touch one place.
- Store: replace the default SQLite/Diesel store with a Postgres-backed implementation of its store traits, encrypting key material. ⚠ VERIFY trait names in the pinned version.

### 7.2 Connection lifecycle
```
UI "Connect WhatsApp" → POST /wa-accounts → row(status=pending_qr)
→ enqueue wa-control:{connect, account_id}
→ wa-engine instance acquires lease  SET wa:lease:{id} {instance} NX PX 30000 (renew every 10s)
→ starts client → emits QR strings → published to WS topic qr:{account_id}
→ user scans → paired → store saved → status=connected → Realtime "wa.status"
On disconnect: auto-reconnect with backoff (1s → 60s); after logout/ban signal: status=logged_out|banned_suspected, stop sends, notify owner.
```
- One live client per account, ever. Lease loss → close client immediately.
- On instance start: claim unowned accounts with status `connected/reconnecting` (round-robin by hash) until capacity (configurable, start 300 per instance ⚠ measure memory).

### 7.3 Inbound
- Client event → normalise → `wa-inbound` queue → worker upserts contact + conversation + message → download media to Supabase Storage (queue `wa-media`) → Realtime `inbox.message` → automation trigger evaluation (`automations` queue).
- Delivery/read receipts update `messages.status`.
- Opt-out keywords (`STOP`, `UNSUBSCRIBE`, `बंद`, configurable) → add to `suppression`, auto-reply confirmation, cancel pending sends.

### 7.4 Outbound
- All sends go through queue `wa-send.{account_id}` (one queue per account, concurrency 1). The wa-engine instance holding the lease runs the Worker for that queue.
- Job payload: `{message_id, to, kind, body, media_key, typing_ms}`. Steps: check suppression + consent → presence "composing" for `typing_ms` → send → update message row → counters.

### 7.5 Ban-risk mitigation (built into the product, not optional)
These defaults are **starting values to tune**, not research-backed numbers.

| Preset | Gap between messages | Daily cap (after warm-up) | Notes |
|---|---|---|---|
| Safe (default) | 20–45 s random | 300 | Typing indicator, spintax required for >50 recipients |
| Normal | 8–20 s random | 800 | Warning shown |
| Fast | 3–8 s random | 1500 | Red confirmation dialog: "Much higher chance WhatsApp bans this number" |

- **Warm-up**: new number cap 30 → 300 over ~14 days; UI shows "Warming up: day 4 of 14".
- **Auto-pause** a number when: failure rate > 15% over last 50 sends, 3 disconnects in 10 min, or logged-out event. Notify owner with reason.
- Send only to contacts with `wa_consent != opted_out` and not suppressed. Show a consent reminder on import.
- **Message variation**: personalisation variables + spintax `{Hi|Hello|Namaste}`; warn when > 50 identical messages would be sent.
- Rotate across multiple numbers in a campaign (round-robin weighted by health score).
- Plain-language **risk banner** on the WhatsApp numbers page and in onboarding: "This connects your WhatsApp like WhatsApp Web. WhatsApp may block numbers that send too many messages to people who don't know them. Use a number you can afford to lose and send only to people who expect to hear from you."

---

## 8. Queues (BullMQ)

Rust uses `bullmq-official` (`use bullmq::{Queue, Worker}`). Redis/Valkey 6.2+. Job payloads are serde enums in `crates/queue`; every job carries `org_id` and an idempotency key.

| Queue | Producer | Consumer | Concurrency | Notes |
|---|---|---|---|---|
| `wa-control` | api | wa-engine | 10 | connect, disconnect, logout, refresh profile |
| `wa-send.{account_id}` | worker, api | wa-engine (lease holder) | 1 per queue | pacing via delayed jobs + rate limiter |
| `wa-inbound` | wa-engine | worker | 20 | persist + fan-out |
| `wa-media` | worker | worker | 5 | download/upload media to Supabase Storage |
| `campaigns` | api | worker | 5 | expand audience → recipients, schedule per-recipient jobs in sending window |
| `calls-dial` | worker | voice-gateway | per carrier CPS limit | outbound call placement; respects calling hours, DND, consent |
| `call-post` | voice-gateway | worker | 5 | upload recording, transcript (Sarvam batch), summary (BYOK LLM), outcome → automations, WA follow-up |
| `automations` | worker, api | worker | 20 | step execution; `wait` steps = delayed jobs |
| `imports` | api | worker | 2 | CSV parse, normalise, dedupe, DND check |
| `dnd-check` | worker | worker | 2 | batch DND scrub ⚠ VERIFY provider/API |
| `tts-render` | api, worker | worker | 4 | pre-render static TTS (greetings, broadcasts) to cache |
| `audio-process` | api | worker | 2 | clip normalise + transcode (ffmpeg) |
| `billing` | all | worker | 5 | settle holds, low-balance alerts, invoices |
| `webhooks-out` | worker | worker | 10 | P1, retries with backoff |

- Default retry: 5 attempts, exponential backoff from 10 s; `removeOnComplete` after 24 h, `removeOnFail` after 7 days.
- **Per-group rate limits are a BullMQ Pro feature** (from memory, ⚠ VERIFY), which is why WhatsApp sending uses one queue per account.
- Bull-board sidecar (Node) at `/admin/queues`, behind basic auth, internal network only.

---

## 9. Telephony and voice pipeline

### 9.1 Carrier abstraction (`crates/carrier`)
```rust
#[async_trait]
pub trait Carrier: Send + Sync {
    async fn search_numbers(&self, q: NumberQuery) -> Result<Vec<AvailableNumber>>;
    async fn buy_number(&self, n: &str) -> Result<OwnedNumber>;
    async fn place_call(&self, req: DialRequest) -> Result<CarrierCallId>;   // from, to, answer_url, stream_url, record=false
    async fn hangup(&self, id: &CarrierCallId) -> Result<()>;
    async fn transfer(&self, id: &CarrierCallId, to: TransferTarget) -> Result<()>;
    async fn browser_token(&self, user: &UserRef) -> Result<BrowserToken>;   // for human dialer
    fn verify_webhook(&self, headers: &HeaderMap, body: &[u8]) -> Result<()>;
    fn parse_event(&self, body: &[u8]) -> Result<CallEvent>;
    fn stream_codec(&self) -> StreamCodec;                                   // e.g. Mulaw8k
}
```
- **Plivo first**: reported ~₹0.60/min local PSTN, ~₹0.34/min browser SDK, ~₹200/number/month ([Frejun](https://frejun.com/teler-blog/voice-api-providers-india/), [TalkEasy](https://talk.groweasy.ai/feed/best/exotel-alternatives-india)). ⚠ VERIFY current INR rate card, pulse billing (30 s?), and **bidirectional audio streaming** support.
- **Exotel** second adapter. ⚠ VERIFY stream/voicebot applet capabilities and pricing.
- Carrier CPS (calls/sec) limit enforced by `calls-dial` queue limiter.

### 9.2 AI call flow (inbound, P0)
```
Caller → Indian number → carrier → webhook POST /carrier/{carrier}/answer
→ api looks up inbound_route → AI agent X
→ responds with carrier XML/JSON: <Stream bidirectional url=wss://voice/.../{call_id}>
→ voice-gateway accepts WS, loads agent config + decrypted BYOK key (in memory only)
→ play recording/AI disclosure notice (cached clip)  → play greeting (clip or cached TTS)
→ loop: caller audio → VAD → brain → agent audio → carrier
→ tool calls (save_field, transfer, end_call, send_whatsapp, schedule_callback)
→ hangup → recorder flushes → enqueue call-post
```

### 9.3 Audio pipeline (`crates/audio`)
- Carrier stream: G.711 μ-law 8 kHz mono, ~20 ms frames (base64 in JSON) ⚠ VERIFY per carrier.
- Decode μ-law → PCM16 8 kHz → resample (crate `rubato`) to 16 kHz for STT/Gemini input. Output from TTS/S2S → resample → 8 kHz → μ-law → carrier.
- Where a provider accepts μ-law directly (OpenAI Realtime may support `g711_ulaw` ⚠ VERIFY), skip transcoding.
- **VAD**: Silero VAD via `ort` (ONNX) or `webrtc-vad`; endpointing 500–700 ms silence (tunable per agent).
- **Barge-in**: when caller speech is detected while agent audio plays → send carrier "clear audio" command ⚠ VERIFY, cancel TTS stream, truncate LLM turn.
- **Recorder**: keep two PCM tracks (caller, agent) with timestamps → on hangup mix to stereo (caller L, agent R) → encode Opus/OGG (crate `opus` or ffmpeg) → Supabase Storage `recordings/{org}/{yyyy}/{mm}/{call_id}.ogg`. Recording via our stream means no carrier recording fee.
- **Latency budget** (target first audio after caller stops talking): ≤ 1.2 s cascaded, ≤ 0.8 s S2S. Log per-turn timings (`vad_end → stt_final → llm_first_token → tts_first_byte → first_frame_sent`).

### 9.4 Human calls (P0)
- Browser dialer uses the carrier's **browser SDK (WebRTC)** with a short-lived token from `GET /calls/browser-token`.
- Recording for human calls: carrier recording or a stream fork to the gateway. Prefer the stream fork (one recorder implementation) if the carrier allows a fork alongside the browser leg ⚠ VERIFY; otherwise use the carrier's recording and download it in `call-post`.

### 9.5 Cost per AI minute (planning numbers, all ⚠ VERIFY)
| Item | Paid by | Approx |
|---|---|---|
| Carrier PSTN | Platform → credits | ₹0.6–1.0 |
| Sarvam STT (cascaded) | Platform → credits (or tenant's Sarvam key) | ~₹0.5 ([Sarvam pricing](https://docs.sarvam.ai/api/getting-started/pricing)) |
| TTS | Sarvam: credits; Free: ~₹0 compute; Clip: ₹0 | Sarvam ₹15–30 per 10k chars |
| LLM / S2S | Tenant (BYOK) | Gemini Live ~$0.02–0.06/min; OpenAI Realtime higher |
| **Platform cost** | | **~₹1.5–2/min**, so sell at ₹2.5–3.5/min and still undercut ₹4–6 competitors |

---

## 10. Speech: TTS engines, voices and clips

### 10.1 Engine options (what the marketer sees)

| UI name | Engine | Where it works | Cost shown in UI |
|---|---|---|---|
| **Premium Indian voices** (Sarvam) | `sarvam` (Bulbul) | Live calls, broadcasts, WA voice notes, previews | "Uses credits" |
| **Free voices** | `free` (self-hosted open-source TTS) | Live calls (if latency OK), broadcasts, WA voice notes, previews | "Free" |
| **Browser voice (preview only)** | `browser` (Web Speech API `speechSynthesis`) | **Previews in the dashboard only** | "Free, preview only" + tooltip "Can't be used on real calls. Pick a Premium or Free voice for calls." |
| **Your recording** | `clip` (uploaded MP3) | Greeting, consent notice, voicemail drop, voice broadcast, WA voice note | "Free" |
| **AI's own voice** | provider voice (S2S mode only) | Live calls when brain mode = Natural voice | "Included in your AI key" |

Rules:
- When an agent uses **Natural voice (S2S)**, the voice picker shows the provider's voices only; TTS engine settings are hidden.
- When an agent uses **Custom voice (cascaded)**, the picker shows Sarvam + Free voices; Browser voices are visible but **disabled for selection** with the tooltip above.
- Any text field that will be spoken (greeting, broadcast text, notice) has a **▶ Preview** button. Preview order of preference: chosen engine via `/tts/preview` (cached); if the user has not picked an engine yet, use browser speech instantly.

### 10.2 `TtsEngine` trait (`crates/speech`)
```rust
#[async_trait]
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> EngineId;
    fn supports_streaming(&self) -> bool;
    async fn synth(&self, req: &TtsRequest) -> Result<AudioBuf>;                 // whole clip (cacheable)
    async fn synth_stream(&self, req: &TtsRequest) -> Result<BoxStream<'static, Result<AudioChunk>>>;
    fn price_estimate_paise(&self, chars: usize) -> i64;
}
```
- **Cache first**: `hash(engine|voice|lang|text|params)` → `tts_cache` → Supabase Storage. Static phrases (greetings, notices, broadcast text) are pre-rendered by `tts-render` jobs so live calls play them instantly and pay once.
- Agent turns are streamed sentence-by-sentence: LLM tokens → sentence splitter (handles `।` Devanagari danda, `?`, `!`, `.`) → TTS stream → audio frames.

### 10.3 Free voice engine (`services/tts-free`)
Candidates, all ⚠ VERIFY licence for commercial use, Hindi quality, and CPU latency **before choosing**:
- **Indus Pocket TTS** (reports ~51 ms to first audio on one CPU thread) and **saryps-labs Pocket TTS Hindi** (~110M params, faster than real-time on CPU). Licences not stated in search results.
- **AI4Bharat Indic Parler-TTS** (20 Indic languages, Apache-2.0 listed but gated; ~938M params, realistically GPU).
- **Kokoro-82M** (Apache-2.0) and **Piper** (licence contested GPL vs MIT): likely weak or no Hindi; English fallback only.
- Runtime: prefer **sherpa-onnx** (has Rust bindings ⚠ VERIFY) if an ONNX export exists; otherwise a small Python FastAPI server exposing `POST /synth` and `POST /synth/stream` (PCM16 24 kHz) on the internal network.
- Phase 9 includes a **bake-off script**: same 20 Hindi/Hinglish sentences across candidates → measure real-time factor, first-byte latency, and record samples for a human listening test. The product owner picks the winner.

### 10.4 Audio clips (uploaded MP3)
- Accept MP3/WAV/M4A/OGG, ≤10 MB, ≤5 min. Validate by decoding (crate `symphonia`), not by extension.
- `audio-process` job: loudness-normalise to −16 LUFS → produce `call_key` (8 kHz μ-law WAV) and `wa_key` (OGG/Opus mono 16 kHz for voice notes ⚠ VERIFY WA voice-note format) → store duration and waveform peaks (for the UI player).
- Where clips can be used: agent greeting, recording-consent notice, voicemail drop, voice broadcast message, WhatsApp voice note, automation "send voice note" step, IVR prompt (P1).
- Show "Used in: 2 agents, 1 campaign" and block deletion while in use.

### 10.5 STT
- Sarvam STT streaming for cascaded agents and batch for post-call transcripts (diarization option). ⚠ VERIFY streaming API shape and per-minute price (sources disagree: ₹0.49/min vs ₹1.25/min).
- Tenant may add their own Sarvam key in AI keys; then Sarvam usage is not charged in credits.

---

## 11. AI agents and BYOK

### 11.1 Providers and modes

| Provider | Natural voice (S2S) | Custom voice (cascaded LLM) | Text tasks (summary, WA auto-reply) |
|---|---|---|---|
| Google Gemini | Gemini Live API (⚠ VERIFY current model ids; some preview Live models retire Nov 2026) | Gemini text streaming | Yes |
| OpenAI | Realtime API (⚠ VERIFY model ids) | Chat/Responses streaming | Yes |
| Anthropic Claude | Not available | Messages API streaming | Yes |

**Claude specifics** (Rust has no official Anthropic SDK, so call the REST API directly over HTTP + SSE):
- Endpoint `POST https://api.anthropic.com/v1/messages` with headers `x-api-key`, `anthropic-version`, `content-type: application/json`; `"stream": true`.
- Model choices offered in the UI: `claude-opus-5-5` (default), `claude-sonnet-5-5`, `claude-haiku-5-5`. Tenants choose; we never silently downgrade. Populate/validate the list with `GET /v1/models` using the tenant key when they click **Test key**.
- Thinking cannot be disabled on Opus 5.5; for live voice turns send `output_config: {effort: "low"}` to keep latency down; summaries use default effort.
- **Do not** send `temperature`/`top_p`/`top_k` (rejected on current API versions), **do not** use assistant prefill, **do not** force `tool_choice` `any`/`tool` (rejected); use `tool_choice: auto` with `strict: true` tool schemas and an instruction naming the tool.
- Put the agent system prompt + tool definitions first and mark with `cache_control` so repeated turns hit the prompt cache.
- Handle `stop_reason: "refusal"`: speak a fixed polite fallback line and offer transfer to a human. Optionally enable server-side fallbacks (beta header `server-side-fallback-2026-07-01`, `fallbacks: "default"`).
- Parse tool inputs with a JSON parser, never by string matching.

### 11.2 `Brain` trait (`crates/agent`)
```rust
pub enum BrainInput { CallerAudio(Pcm16Frame), CallerFinalText(String), ToolResult(ToolResult), Interrupt }
pub enum BrainOutput { AgentAudio(Pcm16Chunk), AgentText(String), ToolCall(ToolCall), EndOfTurn, Error(BrainError) }

#[async_trait]
pub trait Brain: Send {
    async fn start(&mut self, ctx: AgentContext) -> Result<()>;
    async fn send(&mut self, input: BrainInput) -> Result<()>;
    async fn recv(&mut self) -> Option<BrainOutput>;
    async fn close(&mut self) -> Result<UsageReport>;
}
// Implementations: GeminiLiveBrain, OpenAiRealtimeBrain, CascadedBrain { stt: SarvamStt, llm: Box<dyn LlmStream>, tts: Box<dyn TtsEngine> }
```

### 11.3 Agent tools (same schema for all providers)
| Tool | Input | Effect |
|---|---|---|
| `end_call` | `reason` | Speak closing line, hang up |
| `transfer_to_human` | `reason`, `summary` | Transfer to agent group; if none available, take a message |
| `save_field` | `key`, `value` | Write to `calls.captured` and contact field (only keys defined in agent's collect list) |
| `schedule_callback` | `when_iso`, `note` | Create task + automation |
| `send_whatsapp` | `template_id` or `text` | Enqueue WA message to caller from the workspace's default WA number |
| `lookup_contact` | — | Returns known contact fields (name, last order note) |

### 11.4 BYOK key handling
- Add key → encrypt with org DEK → store ciphertext + last4 → **Test key** call (list models / tiny request) → mark valid/invalid. Never return the key to the client again.
- Decrypt only inside `voice-gateway`/`worker` memory for the duration of a call/job. Zeroize after use (`zeroize` crate).
- Per-agent safety limits: max call minutes, max calls/day; per-org monthly "AI usage alert" (we estimate from token usage reported by providers and show it, but it is billed by the provider to the tenant).
- Errors from provider (401/429/quota) → call falls back to "Sorry, I'm having trouble. Connecting you to the team" + transfer/voicemail; agent shows a red badge "AI key problem" with fix link.

### 11.5 WhatsApp AI (P1)
- Automation step "AI reply" uses the same providers in text mode with the agent's knowledge + last N messages; hands off to human on low confidence or keyword. Rate-limited per conversation.

---

## 12. Compliance (India)

All items here are ⚠ VERIFY with TRAI/DoT primary documents and a lawyer before outbound AI calling launches. Sources found were mostly vendor blogs and contradicted each other on number series ([Ozonetel](https://ozonetel.com/voip-in-india/), [Twiching](https://www.twiching.ai/blog/wholesale-voip-termination-india/)).

What the product enforces (`crates/compliance`), configurable as rules data, not hardcoded constants:
1. **Calls originate via a licensed Indian carrier with a valid CLI.** No CLI spoofing; caller ID is always one of the org's owned numbers.
2. **Automated/AI outbound calls** treated as robo-calls under TCCCPR: require org `compliance_profiles.status = approved` (DLT entity/telemarketer IDs entered and verified), dedicated number series as the regulation requires (140xx promotional vs 1600xx/160 service: unresolved), DND scrub before dial unless contact has explicit consent for that purpose.
3. **Calling hours** per org (default 09:00–21:00 IST until verified). Campaign scheduler never dials outside them.
4. **Consent records**: source, timestamp, purpose, evidence; withdrawal is honoured instantly across WA and calls.
5. **AI disclosure**: every AI call starts with "This is an AI assistant calling on behalf of {business}." (text editable, cannot be removed).
6. **Recording notice**: played at the start of recorded calls; recording can be turned off per number/agent.
7. **DPDP Act**: privacy notice template, data export and delete per contact, recording retention setting (default 90 days, auto-delete job). ⚠ VERIFY obligations with counsel.
8. Reported TRAI change (18 Sep 2026) requiring advance declaration of app-initiated calls and CLI ranges: **unverified**. Build the declaration fields into the compliance profile so it is ready either way.

---

## 13. Credits and billing

- Prepaid wallet in **paise**. Top-up via Razorpay Orders → Checkout → webhook `payment.captured` (signature verified, idempotent) → ledger `topup` + GST invoice (PDF to Supabase Storage).
- **Holds**: before a call starts, place a hold for `max_minutes × rate`; on end, settle actual and release the rest. Campaign launch checks `balance ≥ estimate` (or at least 20% with auto-pause when balance hits zero).
- Metered items: call minutes (per carrier pulse), phone number monthly rent, Sarvam STT/TTS characters/minutes (if platform key used), storage over free quota (P1). WhatsApp messages are **not metered** (subscription later, P2).
- Low-balance alerts at threshold (email + in-app banner); hard stop at zero for calls.
- `rates` table is admin-editable; UI always shows prices in ₹ with GST note.

---

## 14. UX and UI design system

### 14.1 UX principles (Ads-Manager-inspired, simpler)

What we **copy** from Facebook Ads Manager:
1. **One main table per object** (Campaigns, Contacts, Calls) with: checkbox column, on/off toggle column, status ("Delivery") column with coloured dot, name as a link, metric columns, totals row.
2. **Top toolbar**: green **Create** button at left; search; filter chips; **date range** at right; **Columns** preset menu (Performance / Delivery / Cost / Custom); **Breakdown** menu (P1); Export.
3. **Bulk actions** appear in the toolbar when rows are selected (Pause, Duplicate, Delete, Add tag).
4. **Guided creation** in a large right-side panel (or full-page for campaigns) with a **left step rail**, the form in the middle, and a **live preview** on the right (phone mock for WhatsApp, script + play button for calls). Autosaves drafts.
5. **Review and publish** step that lists errors (block) and warnings (allow) with "Fix" links.
6. Inline editing of names and budgets/limits from the table (pencil on hover).

What we **avoid** (Ads Manager pain points):
- No three-level tab maze; campaign detail is one page with sections.
- No jargon; every metric has a one-line tooltip in plain words.
- Defaults that work: a marketer can click Next → Next → Publish and get a safe result.
- Progressive disclosure: "Advanced" sections collapsed by default (sending speed, retry rules, model choice).
- Never more than **one primary button** per view.

Ease-of-use rules for marketers:
- **Goal-first creation**: "What do you want to do?" cards: *Send a WhatsApp message to many people*, *Reply automatically on WhatsApp*, *Call people with AI*, *Answer my calls with AI*, *Give my team a call list*.
- **Templates everywhere** (agents, automations, messages), with sample content in Hinglish.
- **Test to self** on every message, voice, and agent ("Send to my WhatsApp", "Call my phone", "Talk in browser").
- **Explain status in sentences**: not "ERR_NOT_CONNECTED" but "Your WhatsApp is disconnected. Open WhatsApp on your phone → Linked devices to check. [Reconnect]".
- **Cost before action**: estimate chip next to the publish button ("≈ ₹420 for 600 calls").
- **Undo** toasts for destructive actions where possible (archive instead of delete).
- Empty states teach: illustration-free, one sentence + primary action + "See an example" link.

### 14.2 Visual direction
- **Mode: Operate** (product UI). Restrained colour: tinted neutrals do 95% of the work; green is the single accent for primary-adjacent highlights, success, active toggles, selection, and the brand mark.
- **Primary button = near-black** (tinted). **Create / Publish = green** (the one brand action per page). This mirrors Ads Manager's single coloured CTA.
- Density: comfortable by default, "Compact rows" toggle on tables.
- Corners: 8 px (controls 6 px). Borders over shadows; shadows only on overlays (popover, dialog, sheet).
- Icons: `lucide-react`, 16 px in tables/buttons, 20 px in nav, 1.5 stroke.
- Motion: 150–200 ms ease-out for state changes; no page-load choreography; respect `prefers-reduced-motion`.

### 14.3 Theme tokens (shadcn, Tailwind v4, OKLCH)
Green hue ≈ 152. Neutrals carry a faint green tint (chroma 0.003–0.012). **Run a contrast check in Phase 3** (all text pairs must pass WCAG AA: 4.5:1 body, 3:1 large text and UI boundaries); adjust lightness, not hue, if any fail.

```css
@import "tailwindcss";
@import "tw-animate-css";

@custom-variant dark (&:is(.dark *));

:root {
  --radius: 0.5rem;

  --background: oklch(0.992 0.003 152);
  --foreground: oklch(0.185 0.012 152);
  --card: oklch(1 0 0);
  --card-foreground: var(--foreground);
  --popover: oklch(1 0 0);
  --popover-foreground: var(--foreground);

  --primary: oklch(0.215 0.014 152);          /* near-black, green tint */
  --primary-foreground: oklch(0.985 0.004 152);
  --secondary: oklch(0.958 0.007 152);
  --secondary-foreground: oklch(0.24 0.014 152);
  --muted: oklch(0.962 0.006 152);
  --muted-foreground: oklch(0.49 0.012 152);
  --accent: oklch(0.948 0.024 152);           /* hover/selected row tint */
  --accent-foreground: oklch(0.26 0.04 152);

  --brand: oklch(0.52 0.15 152);              /* the green: Create/Publish, active, success */
  --brand-foreground: oklch(0.99 0.01 152);
  --success: oklch(0.6 0.15 152);
  --warning: oklch(0.78 0.15 78);
  --warning-foreground: oklch(0.28 0.06 78);
  --info: oklch(0.6 0.12 245);
  --destructive: oklch(0.577 0.215 27);

  --border: oklch(0.912 0.007 152);
  --input: oklch(0.895 0.008 152);
  --ring: oklch(0.6 0.15 152);

  --chart-1: oklch(0.6 0.15 152);
  --chart-2: oklch(0.42 0.02 152);
  --chart-3: oklch(0.76 0.1 160);
  --chart-4: oklch(0.7 0.012 152);
  --chart-5: oklch(0.8 0.13 85);

  --sidebar: oklch(0.975 0.006 152);
  --sidebar-foreground: var(--foreground);
  --sidebar-primary: var(--primary);
  --sidebar-primary-foreground: var(--primary-foreground);
  --sidebar-accent: oklch(0.94 0.02 152);
  --sidebar-accent-foreground: oklch(0.22 0.03 152);
  --sidebar-border: var(--border);
  --sidebar-ring: var(--ring);
}

.dark {
  --background: oklch(0.155 0.008 152);
  --foreground: oklch(0.955 0.005 152);
  --card: oklch(0.185 0.009 152);
  --card-foreground: var(--foreground);
  --popover: oklch(0.2 0.01 152);
  --popover-foreground: var(--foreground);

  --primary: oklch(0.955 0.006 152);          /* near-white in dark mode */
  --primary-foreground: oklch(0.18 0.01 152);
  --secondary: oklch(0.24 0.01 152);
  --secondary-foreground: var(--foreground);
  --muted: oklch(0.235 0.009 152);
  --muted-foreground: oklch(0.7 0.012 152);
  --accent: oklch(0.27 0.03 152);
  --accent-foreground: oklch(0.95 0.02 152);

  --brand: oklch(0.7 0.15 152);
  --brand-foreground: oklch(0.16 0.03 152);
  --success: oklch(0.7 0.15 152);
  --warning: oklch(0.8 0.14 78);
  --warning-foreground: oklch(0.2 0.05 78);
  --info: oklch(0.7 0.12 245);
  --destructive: oklch(0.65 0.2 25);

  --border: oklch(0.285 0.01 152);
  --input: oklch(0.31 0.01 152);
  --ring: oklch(0.7 0.15 152);

  --sidebar: oklch(0.175 0.009 152);
  --sidebar-accent: oklch(0.25 0.025 152);
  --sidebar-border: var(--border);
}

@theme inline {
  --color-background: var(--background);
  --color-foreground: var(--foreground);
  --color-card: var(--card);
  --color-card-foreground: var(--card-foreground);
  --color-popover: var(--popover);
  --color-popover-foreground: var(--popover-foreground);
  --color-primary: var(--primary);
  --color-primary-foreground: var(--primary-foreground);
  --color-secondary: var(--secondary);
  --color-secondary-foreground: var(--secondary-foreground);
  --color-muted: var(--muted);
  --color-muted-foreground: var(--muted-foreground);
  --color-accent: var(--accent);
  --color-accent-foreground: var(--accent-foreground);
  --color-brand: var(--brand);
  --color-brand-foreground: var(--brand-foreground);
  --color-success: var(--success);
  --color-warning: var(--warning);
  --color-warning-foreground: var(--warning-foreground);
  --color-info: var(--info);
  --color-destructive: var(--destructive);
  --color-border: var(--border);
  --color-input: var(--input);
  --color-ring: var(--ring);
  --color-chart-1: var(--chart-1);
  --color-chart-2: var(--chart-2);
  --color-chart-3: var(--chart-3);
  --color-chart-4: var(--chart-4);
  --color-chart-5: var(--chart-5);
  --color-sidebar: var(--sidebar);
  --color-sidebar-foreground: var(--sidebar-foreground);
  --color-sidebar-primary: var(--sidebar-primary);
  --color-sidebar-primary-foreground: var(--sidebar-primary-foreground);
  --color-sidebar-accent: var(--sidebar-accent);
  --color-sidebar-accent-foreground: var(--sidebar-accent-foreground);
  --color-sidebar-border: var(--sidebar-border);
  --color-sidebar-ring: var(--sidebar-ring);
  --radius-sm: calc(var(--radius) - 4px);
  --radius-md: calc(var(--radius) - 2px);
  --radius-lg: var(--radius);
  --radius-xl: calc(var(--radius) + 4px);
  --font-sans: "Geist", "Noto Sans Devanagari", ui-sans-serif, system-ui, sans-serif;
  --font-mono: "Geist Mono", ui-monospace, monospace;
}
```
⚠ VERIFY the exact `globals.css` shape that `shadcn init` generates for the installed version (e.g. whether it adds `@import "shadcn/tailwind.css"`) and merge these tokens into it rather than replacing generated structure.

Add a `brand` button variant: `bg-brand text-brand-foreground hover:bg-brand/90`. Use it only for **Create** and **Publish/Launch/Connect**.

### 14.4 Typography
- One family: **Geist Sans** (UI) + **Geist Mono** (IDs, phone numbers in tables, durations, money columns use `tabular-nums`). Devanagari fallback: **Noto Sans Devanagari**.
- Scale (rem, ratio ~1.2): 12 (meta), 13 (table), 14 (body/default), 16 (section title), 20 (page title), 24 (dashboard numbers). Weights 400/500/600 only.

### 14.5 Layout shell
```
┌──────────────┬────────────────────────────────────────────────────────────┐
│ ▣ Jinz  ▾org │  Page title                     [date range] [?] [avatar]  │
│              │────────────────────────────────────────────────────────────│
│ ⌂ Home       │  [+ Create]  [search…]  [filters ▾]   [Columns ▾] [Export] │
│ ✉ Inbox  12  │  ┌──────────────────────────────────────────────────────┐  │
│ ◎ Campaigns  │  │ ☐ │ On │ Name            │ Status    │ Sent │ Replies │  │
│ ⚡ Automations│  │ ☐ │ ●  │ Diwali offer    │ ● Running │ 1,204│   96    │  │
│ ☎ Calls      │  │ … │    │                 │           │      │         │  │
│ ✦ AI agents  │  └──────────────────────────────────────────────────────┘  │
│ ☺ Contacts   │                                                            │
│ ♪ Library    │                                                            │
│ ▤ Reports    │                                                            │
│              │                                                            │
│ ₹ 1,240 cr ▸ │                                                            │
│ ⚙ Settings   │                                                            │
└──────────────┴────────────────────────────────────────────────────────────┘
```
- Sidebar 240 px, collapsible to 56 px icons (shadcn `Sidebar`). Credits balance pinned above Settings; turns amber below threshold, red at zero.
- Command palette (`⌘K`/`Ctrl K`, shadcn `Command`): jump to any page, "Create campaign", "Call a number", search contacts.
- Mobile (≥360 px): sidebar becomes a sheet; tables switch to card lists; Inbox is the priority mobile screen.

### 14.6 Component vocabulary (shadcn)
Use these and nothing custom unless listed under "app composites": `button, input, textarea, select, combobox (popover+command), checkbox, switch, radio-group, tabs, table, dialog, alert-dialog, sheet, drawer (mobile), popover, tooltip, dropdown-menu, command, calendar + date-range picker, badge, avatar, card, separator, skeleton, sonner (toasts), progress, slider, scroll-area, form (with TanStack Form adapter), sidebar, breadcrumb, chart (recharts), toggle-group, hover-card, accordion, resizable`.

App composites (`components/app/`):
- `DataTable` (TanStack Table + Virtual): selection, column presets, sticky header + first column, totals row, row actions, inline edit, compact toggle, empty/loading/error states.
- `PageHeader`, `Toolbar`, `FilterChips`, `DateRangePicker` (Today, Yesterday, Last 7/30 days, This month, Custom; IST).
- `StatusBadge` (dot + label; maps every status enum to colour + sentence tooltip).
- `CreationLayout` (step rail + form + preview + sticky footer with Back / Save draft / Next or Publish + cost estimate).
- `PhonePreview` (WhatsApp-style bubble preview, variables filled from a sample contact, Hindi rendering).
- `CallScriptPreview` (agent greeting + sample exchange + ▶ play).
- `VoicePicker` (grouped by engine, ▶ sample, disabled browser voices for live calls with tooltip).
- `AudioPlayer` (waveform from stored peaks, speed 1×/1.5×/2×, transcript sync highlight).
- `CostEstimate` chip, `CreditsMeter`, `SetupChecklist`, `EmptyState`, `RiskBanner`, `KeyStatus`.

### 14.7 States (every interactive component)
default, hover, focus-visible (2 px `ring` outline offset 2), active, disabled (opacity .5 + `cursor-not-allowed` + tooltip why), loading (skeleton for content, spinner only inside buttons), error (inline message under field, red border), success (toast).

### 14.8 Copy style
- Sentence case. Short. Verbs on buttons ("Connect WhatsApp", "Launch campaign", "Call my phone").
- Numbers: Indian grouping (`1,20,000`), currency `₹1,240`, times IST `10:30 am`.
- Errors say what happened + how to fix + a button.

---

## 15. Screen-by-screen spec

### 15.0 Route map (TanStack file routes)
```
/login, /signup, /invite/$token
/onboarding                         (workspace setup, then checklist)
/_app (layout with sidebar)
  /                                 Home
  /inbox, /inbox/$conversationId
  /campaigns, /campaigns/new, /campaigns/$id, /campaigns/$id/edit
  /automations, /automations/new, /automations/$id
  /calls, /calls/$id, /calls/dialer
  /agents, /agents/new, /agents/$id
  /contacts, /contacts/$id, /contacts/import, /audiences, /audiences/$id
  /library/voices, /library/clips, /library/templates
  /reports
  /settings/whatsapp, /settings/phone-numbers, /settings/ai-keys, /settings/team,
  /settings/billing, /settings/compliance, /settings/notifications, /settings/developers
```
Search params (date range, filters, columns, sort, page) live in the URL via TanStack Router `validateSearch` (zod) so views are shareable and back-button safe.

### 15.1 Home
- Greeting + **Setup checklist** card (until complete): 5 steps with ticks, progress bar, each "Do it" button.
- KPI row (date range): Messages sent · Replies · Calls · Minutes · Connected rate · Credits used. Each with sparkline + delta vs previous period.
- "Needs attention" list: disconnected numbers, failed campaigns, AI key errors, low credits, compliance incomplete.
- Recent campaigns (mini table, 5 rows) and recent calls.

### 15.2 WhatsApp numbers (Settings → WhatsApp, also from checklist)
- Table: Number, Name, Status, Health, Speed, Today sent / cap, Warm-up, Last active, actions.
- **Connect flow** (sheet):
  1. Risk explainer (2 sentences + checkbox "I understand").
  2. QR (256 px, auto-refresh with countdown ring) + numbered steps: "Open WhatsApp → Settings → Linked devices → Link a device → Scan". Toggle "Link with phone number instead" if supported.
  3. Success: name the number, choose speed (Safe preselected), "Send a test message to myself".
- Statuses with fix text: *Reconnecting* ("We're reconnecting automatically"), *Logged out* ("WhatsApp signed this device out. [Connect again]"), *Banned suspected* ("WhatsApp may have restricted this number. Check the WhatsApp app on the phone.").

### 15.3 Contacts / Import / Audiences
- Contacts `DataTable`: Name, Phone (masked unless permission), Tags, WhatsApp consent, Call consent, DND, Last activity, Owner. Filters: tag, consent, DND, created date, custom fields.
- **Import wizard**: Upload → Map columns (auto-detect name/phone/email; preview 5 rows) → Consent ("These people agreed to hear from us via: ☐ WhatsApp ☐ Calls", source text) → Review (new / updated / invalid counts, download errors CSV) → Import (progress with Realtime).
- Contact page: header (name, phone, tags, Call / WhatsApp buttons), left: fields; middle: **timeline**; right: notes + tasks.
- Audience builder: rule rows ("Tag is any of…", "Last reply within…", "Field equals…") with live count and reachable count ("820 contacts · 790 reachable on WhatsApp · 610 callable").

### 15.4 Inbox
- Three panes: conversation list (virtualised; avatar, name, last message, time, unread, number badge) · chat (bubbles, day separators, media, voice-note player, delivery ticks, internal notes in amber) · contact panel.
- Composer: text with emoji, attach, voice clip from library, quick replies (`/`), template insert, "Send from" number select, Enter to send / Shift+Enter newline.
- Keyboard: `J/K` next/prev conversation, `E` close, `A` assign.

### 15.5 Campaigns
- List `DataTable` with column presets:
  - *Performance*: Sent, Delivered, Read, Replied, Reply rate (WA) · Attempted, Connected, Avg duration, Positive outcomes (calls)
  - *Delivery*: Status, Schedule, Progress bar, Numbers used
  - *Cost*: Estimate, Spent, Cost per reply / per connected call
- **Create campaign** (full-page `CreationLayout`):
  1. **Goal** (cards, see §14.1).
  2. **Audience**: pick audience or create inline; reachable count; exclusions (already contacted in last N days, suppression auto-applied).
  3. **Content**
     - WhatsApp: message editor with variables `{{name}}`, spintax helper, media/voice-clip attach, live `PhonePreview` with sample contact switcher, "Send test to me".
     - AI calls: pick AI agent (or create), caller number, voicemail behaviour (hang up / drop clip), follow-up WhatsApp (optional), retries (no answer → retry after 2 h, max 2).
     - Voice broadcast: clip or TTS text + voice, "press 1 to …" option (P1).
  4. **Schedule & speed**: start now/later, sending window, days, WhatsApp numbers + speed (Advanced: per-number caps).
  5. **Review**: summary card, cost estimate, errors/warnings, compliance check (calls), **Launch** (brand button) with confirmation dialog stating recipients, cost, and timing.
- Campaign page: header with status + Pause/Resume/Stop, KPI cards, progress, recipients table (status per contact, filter failed → "Retry failed"), activity log.

### 15.6 Automations
- List with on/off switch, trigger summary sentence, runs (7d), last run.
- Builder: vertical step list. Each step is a card with icon, sentence summary ("Send WhatsApp: *Thanks for calling, {{name}}…*"), click to edit in right sheet. "+" between steps opens the step picker (Send message, Send voice note, Wait, If/else, Tag, Assign, Update field, Start AI call, Notify). Branches render as indented columns of 2 max.
- Test panel: pick a contact → "Run test" → shows step-by-step what would happen (dry run).

### 15.7 Calls
- Call log `DataTable`: Time, Direction icon, Contact, Number, Handled by (AI agent name / human), Duration, Outcome, Cost, Recording ▶.
- Call page: `AudioPlayer` with waveform, transcript (speaker colours, click line to seek), AI summary, captured fields, outcome, notes, "Send WhatsApp follow-up", "Call back".
- **Dialer** (`/calls/dialer` and a floating mini-dialer available everywhere for Agent role): keypad, recent, call list queue (power dialer: next contact card with notes, "Call", disposition after call), in-call controls (mute, hold, transfer, notes, end), status selector (Available / Busy / Offline).

### 15.8 AI agents
- Gallery of templates + list of agents (status, number assigned, calls 7d, avg duration, success outcome rate).
- Agent editor (`CreationLayout` with tabs instead of steps once created):
  - **Basics**: name, language, purpose template.
  - **Conversation**: Greeting (Text with ▶ preview or Audio clip), "What should the agent do?" (instructions textarea with example chips), "What should it know?" (knowledge textarea / paste FAQ), "Information to collect" (repeatable rows: label, key, required), "Hand over to a human when…" (chips + text), "End the call when…".
  - **Voice & AI**: Mode toggle **Natural voice** (S2S, faster, provider voices) vs **Custom voice** (choose Sarvam/Free voice, works with Claude). Provider + model select (only providers with a valid key are enabled; others show "Add key"). Voice picker. Speaking speed.
  - **Phone**: assign inbound numbers; business hours; outside hours behaviour.
  - **Safety**: max call length, silence timeout, AI disclosure text (editable, not removable), recording on/off.
  - Right side: **Test panel** with "Talk in browser" (mic permission, live transcript bubbles, latency readout), "Call my phone".

### 15.9 Library
- **Voices**: cards grouped by engine (Premium Indian voices / Free voices / Browser preview voices), filter by language and gender, ▶ sample with editable sample text, "Set as default". Browser voices labelled "Preview only".
- **Audio clips**: upload dropzone (MP3/WAV/M4A, ≤10 MB, ≤5 min), list with waveform mini, duration, used-in count, rename, replace, delete (blocked when in use).
- **Templates**: saved WhatsApp messages with variables and media.

### 15.10 Reports
- Overview charts (shadcn chart): messages and replies per day, calls and connected rate per day, minutes and credits per day.
- Tables: by campaign, by WhatsApp number, by AI agent, by human agent. Export CSV.

### 15.11 Settings
- **AI keys**: one card per provider (Gemini, OpenAI, Anthropic, Sarvam) with status (`KeyStatus`: Not added / Working / Problem), last4, "Test", "Replace", "Remove", link "Where do I find my key?" (short steps per provider). Note: "Your key is encrypted. We never show it again."
- **Phone numbers**: buy (search by city/series), list, routing per number (AI agent / team / voicemail / hours), monthly cost.
- **Billing & credits**: balance, top-up (₹500 / ₹2,000 / ₹5,000 / custom), auto-recharge (P1), usage by category chart, ledger table, invoices.
- **Compliance**: business details, DLT IDs, calling hours, recording retention, consent text, AI disclosure text, status badge with what is missing.
- **Team**: members, roles, invites.

---

## 16. Build prompts for Sonnet

### 16.0 Master prompt (paste first in every new session)

```
You are building "Jinz", a multi-tenant SaaS for Indian marketers: WhatsApp automation via QR connect
and AI/human phone calling. The full spec is in docs/SPEC.md and product context in PRODUCT.md.

Rules:
1. Read PRODUCT.md and the SPEC sections named in the phase prompt before writing code.
   Re-read §0 (how to use the spec) and §2 (locked decisions) every session.
2. Build ONLY the current phase. No speculative code for later phases, no unrequested refactors.
3. Items marked "⚠ VERIFY" in the spec are unconfirmed. Check official docs before relying on them.
   If reality differs, follow reality, update docs/SPEC.md in the same change, and tell me.
4. Stack is fixed: Rust (axum, tokio, sqlx, bullmq-official), React 19 + Vite + TS strict,
   TanStack Router/Query/Table/Virtual/Form, shadcn/ui on Tailwind v4, Supabase, Supabase Storage.
5. Never hardcode or log secrets, keys, OTPs, or full phone numbers. Money is integer paise.
   Phone numbers are E.164. Times are stored UTC and displayed IST.
6. UI must follow SPEC §14 (design system) and §15 (screens) exactly: plain-language copy from the
   glossary (§1), one primary action per view, every state (loading/empty/error/disabled) designed.
7. Write tests for business rules (pacing, billing, compliance, parsing). Run cargo fmt, clippy -D warnings,
   cargo test, pnpm typecheck, pnpm lint, pnpm test before you say you are done.
8. Record any assumption you had to make in docs/DECISIONS.md.
9. Finish with: what you built, how to run it, the acceptance checks you ran with results,
   anything you could not verify, and the exact next phase to run.
```

### 16.1 Phase 0: Repository and local dev

```
Phase 0. Read SPEC §2, §4, §5.
Goal: empty-but-running monorepo.
Build:
- Cargo workspace with apps/{api,wa-engine,worker,voice-gateway} and crates listed in §5
  (crates may be stubs with lib.rs only, except core).
- crates/core: UUIDv7 ids, Paise(i64) newtype with INR formatting, E164 phone newtype with
  Indian normalisation (accept 10-digit, 0-prefixed, +91, 91-prefixed), IST time helpers, error type.
  Unit tests for phone normalisation and money formatting.
- apps/api: axum server with GET /health, structured JSON logging (tracing), config from env (figment or envy).
- apps/web: Vite + React 19 + TS strict, pnpm. Do NOT add UI yet beyond a placeholder route.
- supabase/: `supabase init`; empty migrations folder.
- infra/docker-compose.yml: valkey 7+, api, web (vite dev), bull-board placeholder.
- .env.example with every variable documented. .editorconfig, rustfmt.toml, Makefile/justfile with
  `dev`, `test`, `lint`, `fmt`.
- GitHub Actions CI: cargo fmt --check, clippy -D warnings, cargo test, pnpm typecheck/lint/test/build.
Acceptance:
- `just dev` (or make) starts valkey + api + web; curl /health returns {"ok":true}.
- CI config runs locally with `act` or the commands individually pass.
- Phone normalisation tests cover: "9876543210", "09876543210", "+91 98765 43210", "919876543210", invalid inputs.
```

### 16.2 Phase 1: Database, auth, tenancy

```
Phase 1. Read SPEC §4.3, §6 (all), §13 (ledger shape only).
Goal: schema + RLS + auth plumbing.
Build:
- Supabase migrations for ALL tables in §6.1 (yes, all, so later phases don't churn the schema),
  enums, indexes listed, updated_at triggers, RLS helpers is_member/has_role, RLS policies per §6.2.
- seed.sql: one org, one owner user, global voices placeholder rows, default rates.
- crates/auth: verify Supabase JWT via JWKS (cache keys), extract user_id; axum extractor `AuthUser`
  and `OrgContext` (org_id from X-Org-Id header, membership + role checked against DB).
- crates/db: sqlx pool, compile-time-checked queries for orgs/members/invites.
- crates/crypto: envelope encryption (AES-256-GCM, per-org DEK wrapped by MASTER_KEY from env),
  with zeroize. Tests: round-trip, tamper detection, key rotation (re-wrap DEK).
- API: POST /orgs, GET /me (user + orgs + roles), POST /orgs/{id}/invites, POST /invites/accept,
  GET/PATCH /orgs/{id}/members. OpenAPI via utoipa at /openapi.json.
- audit_log writes for invite/role changes.
Acceptance:
- `supabase db reset` applies cleanly.
- RLS test (SQL or Rust integration test): user A cannot read org B rows on any tenant table.
- Requests without valid JWT → 401; wrong org → 403; agent role cannot change roles → 403.
```

### 16.3 Phase 2: Queues and realtime foundation

```
Phase 2. Read SPEC §8, §4.2, D4.
Goal: prove BullMQ-in-Rust and Realtime work end to end.
Build:
- Spike first: tiny program using bullmq-official adding a delayed job and consuming it with a Worker,
  plus a rate-limited queue. Confirm API names from docs.rs for the exact version you pin.
  If the crate cannot do delayed jobs, retries with backoff, or rate limits, STOP and report options.
- crates/queue: queue name constants, typed job enum (serde), producer helpers with idempotency key
  (jobId), consumer scaffolding with graceful shutdown.
- apps/worker: runs consumers; a `noop` queue for testing.
- crates/realtime: publish Broadcast events to private channel org:{org_id} via Supabase Realtime
  (verify the server-side API). Web side: lib/realtime.ts subscribes after login and logs events.
- bull-board Node sidecar in docker-compose on internal network with basic auth.
Acceptance:
- Enqueue a job via a debug endpoint → worker processes it → Realtime event received in the browser console.
- Delayed job fires within ±1 s of schedule; failed job retries with backoff (test).
- bull-board shows the queues.
```

### 16.4 Phase 3: Frontend shell and design system

```
Phase 3. Read PRODUCT.md, SPEC §14 (all), §15.0, §15.1, §1 glossary.
Use the impeccable skill (Operate mode) and shadcn. Before UI edits, read impeccable's craft-floor reference.
Goal: the app shell, design tokens, and auth screens. No feature pages yet.
Build:
- shadcn init (Tailwind v4). Merge §14.3 tokens into the generated globals.css (keep generated structure).
  Add `brand` button variant. Fonts: Geist, Geist Mono, Noto Sans Devanagari (self-host via @fontsource).
- Write docs/DESIGN.md summarising tokens, type scale, components, states, copy rules from §14.
- Contrast check script (node, using culori or similar): every foreground/background token pair used for
  text must pass WCAG AA in light and dark. Fix lightness values if not, and update §14.3.
- TanStack Router (file routes) with the full route map from §15.0 as placeholder pages using PageHeader
  + EmptyState so navigation works. TanStack Query client with sensible defaults (staleTime 30s,
  retry 1, refetchOnWindowFocus for lists).
- lib/api: generated client from /openapi.json (openapi-typescript + openapi-fetch), auth header,
  X-Org-Id header, error mapping to toasts.
- Layout: shadcn Sidebar (collapsible), top bar with date-range slot, avatar menu, org switcher,
  credits meter (placeholder value), ⌘K command palette with navigation commands, light/dark/system theme.
- Auth: /login and /signup (email OTP + Google) via Supabase JS; /onboarding workspace form (POST /orgs).
- App composites: PageHeader, Toolbar, FilterChips, DateRangePicker (IST presets), StatusBadge, EmptyState,
  DataTable (TanStack Table + Virtual: selection, sticky header, column presets, compact toggle,
  loading skeleton, empty, error) with a demo route using fake data, CostEstimate chip, SetupChecklist.
- Home page per §15.1 with the checklist wired to real data where available (orgs/members), others stubbed
  behind clearly named TODO hooks.
Acceptance:
- Light and dark both pass the contrast script.
- Keyboard: every control reachable, visible focus ring, ⌘K works, sidebar collapses.
- 360 px width: no horizontal scroll; sidebar becomes a sheet; DataTable demo becomes cards.
- Run the impeccable detector on changed UI files and fix findings.
- Screenshot Home, Login, DataTable demo (light + dark, desktop + mobile) and include paths in the summary.
```

### 16.5 Phase 4: WhatsApp connect

```
Phase 4. Read SPEC §7.1–7.2, §7.5 (risk banner text), §15.2, §6 (wa_* tables).
Goal: connect a WhatsApp number by QR and keep it connected.
Build:
- Pin whatsapp-rust to an exact version; read its docs/README for that version. Wrap in crates/wa.
- Postgres-backed store implementing the crate's store traits; encrypt key material with crates/crypto.
- apps/wa-engine: Redis lease per account (SET NX PX, renew, release on shutdown), capacity limit,
  reconnect with exponential backoff, status transitions, QR stream → WebSocket topic.
- API: POST /wa-accounts (create + enqueue connect), GET /wa-accounts, DELETE (logout + wipe session),
  PATCH (name, speed preset), WS /ws/wa-accounts/{id}/qr (auth'd).
- Pair-by-phone-code if the pinned crate supports it; otherwise hide the toggle.
- UI per §15.2: table, connect sheet (risk explainer + checkbox, QR with countdown, steps, success step),
  status fix text, realtime status updates. "Send test message to myself" (direct send, bypasses campaign).
Acceptance:
- Real phone: scan QR → status Connected within 10 s → restart wa-engine → session restores without QR.
- Kill the instance holding the lease → another instance takes over within 40 s (two-instance test).
- Logout from phone → status Logged out shown with fix text.
- Session blobs in DB are ciphertext (inspect a row).
```

### 16.6 Phase 5: Contacts, import, audiences

```
Phase 5. Read SPEC §3.3, §6 (contacts…imports), §15.3, §12 items 4 and 7.
Build:
- Contacts CRUD API with filtering, sorting, cursor pagination; custom fields; tags; suppression list.
- Import: upload to Supabase Storage (presigned PUT), mapping API, `imports` queue job (CSV + XLSX via calamine),
  normalise phone (crates/core), dedupe/merge rules (phone is key; non-empty incoming values win unless
  "keep existing" chosen), consent capture into `consents`, error report CSV. Progress via Realtime.
- Audiences: filter JSON → SQL builder (whitelisted fields/operators only, parameterised), live count,
  reachable counts per channel (consent, suppression, DND).
- Contact timeline endpoint (union of messages, calls, notes, campaign events), cursor paginated.
- UI per §15.3: contacts DataTable, import wizard (4 steps), contact page with timeline, audience builder.
Acceptance:
- Import a 50k-row CSV in < 2 min locally with progress; invalid rows reported with reasons.
- Filter SQL builder rejects unknown fields/operators (tests); no string concatenation of user input.
- Reachable counts exclude suppressed and opted-out contacts (tests).
```

### 16.7 Phase 6: Inbox

```
Phase 6. Read SPEC §7.3, §7.4, §3.4, §15.4.
Build:
- wa-inbound pipeline: persist messages, upsert contact/conversation, unread counts, receipts,
  media download (wa-media) to Supabase Storage, opt-out keywords → suppression + confirmation reply.
- Outbound: per-account queue wa-send.{id}, worker inside wa-engine lease holder, presence typing,
  suppression/consent check, message status updates.
- API: conversations list (filters, search), messages (cursor), send message (text/media/clip),
  assign, close, notes, quick replies CRUD. Signed Supabase Storage GET URLs for media.
- UI per §15.4: three-pane inbox, virtualised list and messages, composer with quick replies (/),
  voice-note player, realtime append via setQueryData, keyboard shortcuts.
Acceptance:
- Message from phone appears in < 2 s; reply from inbox reaches phone; ticks update.
- "STOP" from a contact suppresses them and blocks later sends (test).
- 10k-message conversation scrolls smoothly (virtualised) and loads older pages on scroll.
```

### 16.8 Phase 7: WhatsApp campaigns

```
Phase 7. Read SPEC §3.5, §7.5, §8 (campaigns, wa-send), §15.5, §14.1.
Build:
- Campaign CRUD + state machine (draft → scheduled → running ↔ paused → completed/stopped/failed),
  transitions validated server-side.
- Launch: expand audience → campaign_recipients (excluding suppressed/opted-out), distribute across
  selected numbers weighted by health, schedule per-recipient send jobs respecting window, days,
  speed preset gaps (random), daily caps, warm-up caps. Spintax + variables renderer with tests.
- Auto-pause rules from §7.5; health score calc job.
- Stats aggregation (sent/delivered/read/replied/failed) updated incrementally; Realtime progress.
- UI per §15.5: campaigns DataTable with column presets, full-page creation flow (Goal, Audience,
  Content with PhonePreview + send test, Schedule & speed, Review with errors/warnings + Launch dialog),
  campaign detail page with pause/resume/stop and recipients table + "Retry failed".
Acceptance:
- Unit tests: pacing never sends two messages from one number closer than the preset minimum; daily cap
  respected across midnight IST; window respected; warm-up cap schedule correct.
- Pause stops new sends within one gap interval; resume continues without duplicates (idempotent job ids).
- A 200-recipient test campaign on a real number completes with correct stats.
```

### 16.9 Phase 8: Automations

```
Phase 8. Read SPEC §3.6, §15.6, §8 (automations).
Build:
- Trigger evaluation from events (message received/keyword/first message, tag added, audience entry,
  call ended with outcome, missed call, schedule). Steps engine with versioned definitions, waits as
  delayed jobs, if/else conditions, idempotent step execution, loop protection (max steps per run,
  one active run per contact per automation unless allowed).
- Templates: "Welcome new leads", "Missed call → WhatsApp", "No answer → WhatsApp follow-up".
- UI per §15.6: list, vertical builder with step cards + right sheet editors, step picker, dry-run test panel.
Acceptance:
- Dry run shows exact steps for a chosen contact without sending.
- Editing a live automation doesn't break in-flight runs (they finish on their version).
```

### 16.10 Phase 9: Voices, audio clips, TTS

```
Phase 9. Read SPEC §10 (all), §15.9, D10.
Build:
- crates/audio: μ-law encode/decode, resampling (rubato), loudness normalisation, waveform peaks, mixing.
- Audio clips: upload (presigned), validation by decoding (symphonia), audio-process job → call_key,
  wa_key, duration, peaks. Used-in tracking; delete blocked when in use.
- crates/speech: TtsEngine trait; Sarvam engine (verify API: voices, languages, streaming, formats);
  tts_cache with Supabase Storage; tts-render job; /tts/preview endpoint (rate-limited, cached).
- Free TTS: bake-off script over the candidates in §10.3 (20 fixed Hindi/Hinglish/English sentences),
  output a markdown table (RTF, first-byte latency, licence, notes) + WAV samples to docs/tts-bakeoff/.
  Implement services/tts-free for the best candidate ONLY after I pick it; until then implement the
  engine behind a feature flag with the top candidate.
- Browser voices: frontend util using speechSynthesis.getVoices() (wait for voiceschanged), filter hi-IN/en-IN,
  used only for previews.
- UI: Library → Voices (grouped by engine, ▶ sample, default), Audio clips (dropzone, list, waveform),
  VoicePicker composite with disabled browser voices for live-call contexts + tooltip.
Acceptance:
- Upload an MP3 → playable call and WA versions created; a corrupt file is rejected with a clear message.
- Same TTS request twice → second served from cache (log shows cache hit, no Sarvam call).
- Browser voices can never be saved as an agent or campaign voice (API validation + UI).
```

### 16.11 Phase 10: Telephony and human calls

```
Phase 10. Read SPEC §9.1, §9.4, §3.7, §15.7, §13 (holds), §12 items 1, 3, 6.
Build:
- crates/carrier: trait + Plivo adapter (verify current API: number search/buy, call placement, answer
  webhook format, signature verification, browser SDK token, audio stream XML/JSON). Exotel adapter stub.
- Phone numbers: search/buy/release, monthly rent ledger, inbound routing config.
- Human calling: browser token endpoint, dialer UI (keypad, in-call controls, disposition, notes),
  inbound ring to available agents (ring-all / round-robin), voicemail fallback (clip).
- Calls table lifecycle from carrier events; recording per §9.4 with consent notice played first;
  call-post: upload recording, Sarvam batch transcript with diarization, summary (BYOK LLM if key, else skip).
- Billing holds on call start; settle on end using carrier pulse rules.
- UI per §15.7: call log, call page with AudioPlayer + transcript seek, floating mini-dialer for Agent role.
Acceptance:
- Real inbound and outbound calls through the browser on a test number, recorded, transcribed, billed.
- Webhook signature failures return 401 and are logged; duplicate webhooks are idempotent.
- Calls cannot be placed outside calling hours (test) or to suppressed numbers.
```

### 16.12 Phase 11: AI agents (inbound) and BYOK

```
Phase 11. Read SPEC §11 (all), §9.2, §9.3, §10.2, §17, §15.8, §15.11 (AI keys).
Build:
- AI keys: add/test/replace/remove for gemini/openai/anthropic/sarvam; encrypted; Test key lists models.
- crates/llm: streaming text clients for Gemini, OpenAI, Anthropic (raw HTTP + SSE; Anthropic rules in
  §11.1: no temperature, no prefill, tool_choice auto + strict tools, effort low for live turns,
  cache_control on system+tools, refusal handling). Realtime clients for Gemini Live and OpenAI Realtime
  (verify current model ids, audio formats, session config, tool calling).
- crates/agent: Brain trait; CascadedBrain (Sarvam streaming STT → LLM stream → sentence splitter →
  TtsEngine stream) and S2S brains; tools from §11.3; prompt builder from §17.1; per-turn latency logging.
- voice-gateway: carrier media WebSocket, VAD + endpointing, barge-in, greeting + notices from cache,
  limits (max minutes, silence), graceful provider-failure fallback (transfer/voicemail), recorder.
- Agent editor UI per §15.8 including "Talk in browser" test (browser mic → WebSocket → same gateway
  pipeline, no carrier) and "Call my phone".
- Agent templates (5) with Hinglish examples.
Acceptance:
- Inbound call to a number routed to an agent: greeting plays < 1 s after answer; median response
  latency logged (target ≤ 1.2 s cascaded, ≤ 0.8 s S2S); barge-in stops agent speech within 300 ms.
- Same agent works with each provider (Claude only in Custom voice mode).
- Invalid/expired key → caller hears fallback line and is transferred; agent shows "AI key problem".
- Keys never appear in logs (grep test logs for key prefixes).
```

### 16.13 Phase 12: Outbound AI and voice campaigns + compliance

```
Phase 12. Read SPEC §12 (all), §3.5 (AI call campaign, voice broadcast), §8 (calls-dial), §15.5, §15.11 (Compliance).
Build:
- Compliance profile UI + API; rules engine (calling hours, consent per purpose, DND status, suppression,
  profile approved) as a single `can_dial(contact, campaign) -> Result<(), Reason>` with exhaustive tests.
- DND scrub integration (verify provider/API; if none available, mark as manual upload of scrub results).
- calls-dial queue with carrier CPS limiter, retries for no-answer/busy, voicemail detection or clip drop.
- AI call campaigns and voice broadcast campaigns in the campaign flow; outcomes → recipients table;
  optional WhatsApp follow-up via automations.
Acceptance:
- can_dial tests cover every rule and reason message shown in UI.
- Launch is blocked with a clear checklist when compliance profile is incomplete.
- A 20-contact AI call campaign runs end to end on test numbers with correct outcomes and billing.
```

### 16.14 Phase 13: Credits and billing

```
Phase 13. Read SPEC §13, §15.11 (Billing).
Build: Razorpay orders + checkout + webhook (signature, idempotency), ledger, holds, rates admin,
low-balance alerts, hard stop at zero for calls, GST invoice PDF (typst or printpdf) to Supabase Storage,
Billing UI (balance, top-up, usage chart, ledger, invoices), credits meter live in sidebar.
Acceptance:
- Ledger invariants test: balance_after always equals previous + amount; no negative balance except
  documented in-call overrun; concurrent settles are serialised (row lock) and tested.
- Test-mode Razorpay payment credits the wallet exactly once even if the webhook is delivered twice.
```

### 16.15 Phase 14: Reports

```
Phase 14. Read SPEC §3.10, §15.1, §15.10.
Build: daily rollup tables/materialised views (IST days), reports API with date range, Home KPIs with
deltas + sparklines, Reports page charts + tables + CSV export, "Needs attention" feed.
Acceptance: numbers in reports match raw-table counts for a seeded dataset (test).
```

### 16.16 Phase 15: Hardening and deploy

```
Phase 15. Read SPEC §4.3, §18, §19.
Build: rate limiting, audit log coverage, recording retention auto-delete, contact export/delete (DPDP),
OpenTelemetry traces + Prometheus metrics (calls active, queue depth, WA connected, latency p50/p95),
Sentry for web + Rust, backups, Caddy TLS, production docker-compose for Mumbai VMs, runbooks in
docs/RUNBOOKS.md (WA ban wave, carrier outage, provider outage, Redis loss).
Run the impeccable audit and polish passes on all main screens.
Acceptance: §18 checklist fully green, with evidence.
```

---

## 17. Runtime AI prompts

These are the prompts the **product** sends to the tenant's LLM. Variables in `{{ }}` are filled by `crates/agent` prompt builder. Keep the stable parts first (cacheable), volatile parts (caller info, time) last.

### 17.1 Voice agent system prompt (cascaded and S2S)

```
You are {{agent_name}}, a phone assistant for {{business_name}}. You are speaking on a live phone call
in India. You are an AI assistant and you must never claim to be human.

LANGUAGE
- Speak {{language_label}}. If the caller switches between Hindi and English, match them naturally (Hinglish is fine).
- Use simple, everyday words. Say numbers the way people say them in India ("nau baje", "do hazaar rupaye").

HOW TO TALK ON THE PHONE
- Keep each reply to one or two short sentences. Ask one question at a time.
- No lists, no markdown, no emojis, no URLs. Everything you write will be spoken aloud.
- If you did not understand, ask the caller to repeat briefly.
- If the caller interrupts, stop and listen.

YOUR JOB
{{instructions}}

WHAT YOU KNOW
{{knowledge}}
If the answer is not in what you know, say you will have a team member confirm, and use save_field
to note the question. Never invent prices, dates, policies, or promises.

INFORMATION TO COLLECT
{{#each collect_fields}}- {{label}} (key: {{key}}){{#if required}} - required{{/if}}
{{/each}}
When the caller gives one of these, call save_field with the key and value. Confirm important details
(phone numbers, dates, amounts) by repeating them back.

HAND OVER TO A HUMAN
Call transfer_to_human when: {{handoff_rules}}. Also when the caller asks for a person, is upset,
or the topic is outside your job.

ENDING THE CALL
{{ending_rules}}
Before ending, briefly summarise what will happen next, thank the caller, then call end_call.
Call end_call immediately (politely) if the caller is abusive or asks not to be called again;
in the second case first call save_field with key "do_not_call" and value "yes".

TOOLS
Use the tools provided when the rules above say so. Do not describe tool calls out loud.

CALL CONTEXT
- Direction: {{direction}}   Caller: {{contact_name_or_unknown}}   Known details: {{contact_known_fields}}
- Current time (IST): {{now_ist}}   Business hours: {{business_hours}}
```

### 17.2 Greeting defaults (spoken before the first model turn)
- Hindi: `नमस्ते! मैं {{business_name}} की ओर से AI असिस्टेंट {{agent_name}} बोल रही हूँ। यह कॉल रिकॉर्ड की जा सकती है। मैं आपकी कैसे मदद कर सकती हूँ?`
- English: `Hello! I'm {{agent_name}}, an AI assistant for {{business_name}}. This call may be recorded. How can I help you today?`
- Hinglish: `Namaste! Main {{business_name}} ki taraf se AI assistant {{agent_name}} bol rahi hoon. Yeh call record ho sakti hai. Batayiye, main aapki kya madad kar sakti hoon?`

(Gendered verb forms follow the voice's gender setting.)

### 17.3 Post-call summary (structured output)

```
System: You summarise phone calls for a small business team. Be factual and brief. Use only what is in
the transcript. If something is unclear, say "unclear". Write in English even if the call was in Hindi.

User:
Business: {{business_name}}   Agent purpose: {{agent_purpose}}
Fields we wanted: {{collect_fields_keys}}
Transcript (speaker: text):
{{transcript}}

Return JSON matching this schema:
{
  "summary": "2-3 sentences",
  "outcome": one of {{allowed_outcomes}},
  "sentiment": "positive" | "neutral" | "negative",
  "captured": { "<field_key>": "<value or null>" },
  "follow_up": { "needed": boolean, "when": "ISO-8601 or null", "note": "string" },
  "do_not_call": boolean
}
```
(Use the provider's structured-output feature: Anthropic `output_config.format`, OpenAI JSON schema response format, Gemini response schema. Validate with serde before saving.)

### 17.4 WhatsApp AI reply (P1)

```
You reply to WhatsApp messages for {{business_name}}. Reply in the customer's language (Hindi, English
or Hinglish). Keep replies under 60 words, friendly, no markdown headings. Use only the knowledge below.
If you are not sure, or the customer asks for a person, reply exactly: HANDOFF
Knowledge:
{{knowledge}}
Recent conversation (oldest first):
{{last_messages}}
```

### 17.5 Agent templates (seed data)
| Template | Purpose (instructions seed) | Collect | Hand-off | Outcomes |
|---|---|---|---|---|
| Receptionist | Answer questions about the business, take messages, book callbacks | name, reason, callback_time | asks for person, complaint | info_given, message_taken, callback_booked, transferred |
| Lead qualifier | Ask 3–5 qualifying questions about need, budget, timeline | name, need, budget, timeline, city | hot lead wants to buy now | qualified, not_interested, callback, wrong_number |
| Appointment booker | Offer available slots, confirm one | name, preferred_date, preferred_time | reschedule conflict | booked, no_slot, callback |
| Payment reminder | Remind politely about due amount and date; never threaten | promise_date, reason | dispute | promised, paid_already, dispute, callback |
| Feedback survey | Ask 3 questions with 1–5 rating, collect comments | rating_1..3, comment | complaint | completed, partial, declined |

---

## 18. Definition of done and verification

A phase is done only when:
- [ ] All acceptance checks of the phase were run, with results reported.
- [ ] `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` pass.
- [ ] New API endpoints are in OpenAPI and the TS client is regenerated.
- [ ] RLS covers every new table; tenancy test extended.
- [ ] UI: loading, empty, error, disabled states exist; keyboard reachable; 360 px works; light + dark pass contrast; copy uses glossary words.
- [ ] No secrets or full phone numbers in logs (grep check).
- [ ] `docs/DECISIONS.md` updated with assumptions; `docs/SPEC.md` updated where reality differed.

Launch gate (before first paying customer):
- [ ] Carrier rates, streaming, and pulse billing verified and `rates` set with margin.
- [ ] Compliance items in §12 reviewed by counsel; outbound AI remains disabled until approved.
- [ ] Free TTS licence confirmed for commercial use.
- [ ] Load test: 50 concurrent AI calls on one gateway with p95 response latency within target; 300 WA accounts on one wa-engine within memory budget.
- [ ] Backup restore drill done.

---

## 19. Open items to verify before launch

| # | Item | Why it matters | Where |
|---|---|---|---|
| V1 | Plivo India INR rate card, pulse billing, number KYC flow, bidirectional audio streaming | Cost model + AI calls depend on it | Plivo docs/sales |
| V2 | Exotel streaming/voicebot capability and pricing | Second carrier | Exotel docs/sales |
| V3 | TRAI number series for automated calls (140xx vs 1600xx/160), DLT steps, DND scrub access, calling hours, Sept 2026 A2P declaration | Legal ability to run outbound AI | TRAI/DoT, counsel |
| V4 | DPDP Act obligations for recordings/transcripts, retention | Privacy compliance | Counsel |
| V5 | `whatsapp-rust` pinned version: store traits, pair-by-code support, media + voice-note format | WA engine design | docs.rs |
| V6 | `bullmq-official` features: delayed jobs, rate limiter, retries, events | Queue design | docs.bullmq.io/rust |
| V7 | Supabase Mumbai region; Realtime server-side Broadcast + private channels | Realtime design | Supabase docs |
| V8 | Sarvam STT streaming API + real price (₹0.49/min vs ₹1.25/min conflict); TTS streaming; voices list | Cascaded cost + latency | Sarvam docs |
| V9 | Gemini Live + OpenAI Realtime current model ids, audio formats (μ-law support), Hindi quality, pricing | S2S brains | Provider docs |
| V10 | Free TTS candidate licences, Hindi quality, CPU latency (bake-off) | Free voice option | Model cards |
| V11 | WhatsApp voice-note format requirements (OGG/Opus params) | Clips as voice notes | whatsapp-rust docs / testing |
| V12 | BullMQ per-group rate limiting availability (Pro vs OSS) | Confirms one-queue-per-account choice | BullMQ docs |

---

### Sources used for this spec
- [BullMQ for Rust announcement](https://bullmq.io/news/260712/rust-release/) · [BullMQ Rust docs](https://docs.bullmq.io/rust/introduction)
- [whatsapp-rust on docs.rs](https://docs.rs/crate/whatsapp-rust/latest)
- [Frejun: Voice API providers India](https://frejun.com/teler-blog/voice-api-providers-india/) · [TalkEasy: Exotel alternatives](https://talk.groweasy.ai/feed/best/exotel-alternatives-india)
- [Ozonetel: VoIP regulations in India](https://ozonetel.com/voip-in-india/) · [Twiching: VoIP termination India](https://www.twiching.ai/blog/wholesale-voip-termination-india/)
- [Sarvam pricing](https://docs.sarvam.ai/api/getting-started/pricing)
- [Cekura: Gemini Live pricing](https://www.cekura.ai/blogs/gemini-live-api-pricing) · [Fora Soft: OpenAI Realtime pricing](https://www.forasoft.com/blog/article/openai-realtime-api-pricing)
- [Telnyx media streaming](https://developers.telnyx.com/docs/voice/programmable-voice/media-streaming) (pattern reference)
- [shadcn theming](https://ui.shadcn.com/docs/theming) · [shadcn Tailwind v4](https://ui.shadcn.com/docs/tailwind-v4)
- Free TTS candidates: [Indus Pocket TTS](https://huggingface.co/Indus-Labs/indus-pocket-tts) · [Pocket TTS Hindi](https://huggingface.co/saryps-labs/pocket-tts-hindi) · [Indic Parler-TTS](https://dev.co/ai/llms/indic-parler-tts)
