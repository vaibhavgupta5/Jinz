# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

- Frontend: React 19 + Vite + TypeScript, TanStack (Router, Query, Table, Virtual, Form), shadcn/ui on Tailwind v4.
- Backend: Rust (axum + tokio), BullMQ on Redis/Valkey via the official `bullmq-official` crate.
- Data: Supabase (Postgres + Auth + Realtime). Object storage: Supabase Storage (S3-compatible API).
- Full detail: `docs/SPEC.md`.

## Users

Primary user: a **marketer at an Indian SMB or agency**, not technical, used to tools like Facebook Ads Manager, Canva, and WhatsApp Business app. They want to reach leads on WhatsApp and by phone, follow up automatically, and see what worked, without understanding APIs, SIP, or models.

Secondary users:
- **Support / sales agent**: answers the shared WhatsApp inbox and takes or makes calls from the browser.
- **Workspace owner**: tops up credits, connects numbers, pastes AI keys, invites the team.

## Product Purpose

One workspace to:
1. Connect WhatsApp numbers by scanning a QR code, then broadcast, auto-reply, and chat as a team.
2. Make and receive normal phone calls (India PSTN), either by a human in the browser or by an AI agent that uses the customer's own Gemini / Claude / OpenAI key.
3. Record calls, transcribe them, summarise them, and follow up on WhatsApp automatically.

Success: a marketer launches their first WhatsApp campaign or AI call campaign within 10 minutes of signing up, without help.

## Positioning

- **Cheapest AI calling in India**: BYOK LLM, Sarvam or free self-hosted voices, Indian carrier rates, prepaid INR credits. Target platform cost well under competitors' ₹4–6/min all-in.
- **WhatsApp + phone in one campaign**: call a lead, then send the WhatsApp follow-up automatically, in the same campaign and the same contact timeline.
- **Ads-Manager-familiar UX**: campaigns, audiences, and results in one table, with guided creation.

## Operating Context

- India only. Calls on Indian numbers through Indian licensed cloud-telephony providers (Plivo / Exotel class).
- Languages at launch: Hindi, English, Hinglish (agent). UI in English.
- Billing: prepaid INR credits via Razorpay; 18% GST invoices.
- WhatsApp connection is unofficial (WhatsApp Web multi-device protocol). Numbers can be banned; the product must say so plainly and push safe sending.

## Capabilities and Constraints

- AI voice options: Sarvam TTS (paid), free self-hosted open-source TTS (server), browser speech (preview only, never on live calls), uploaded MP3 clips (pre-recorded, played as-is).
- AI brains: BYOK Gemini, Claude, OpenAI. Speech-to-speech (Gemini Live, OpenAI Realtime) or cascaded (STT → LLM → TTS; Claude is cascaded only).
- Compliance: TRAI TCCCPR / DLT rules for automated outbound calls, DND scrubbing, consent, DPDP Act for recordings. Exact rules must be verified before launch (see SPEC §12).
- Undecided: final carrier (Plivo vs Exotel), free TTS model choice (licence + Hindi quality check), launch scale numbers.

## Brand Commitments

- Working name: **Jinz** (folder name; confirm before shipping).
- Palette is user-pinned: white, black, gray, with a green tint. Green is the only accent.

## Evidence on Hand

None yet. No customers, testimonials, logos, or metrics exist. Do not fabricate any.

## Product Principles

1. **A marketer can do it alone.** Every task has a guided path with sensible defaults; no jargon on screen.
2. **Safe by default.** Slow, human-like WhatsApp sending and compliant calling are the defaults; risky options need an explicit choice.
3. **Cost is visible.** Every campaign shows its estimated credit cost before launch and its actual cost after.
4. **One contact, one timeline.** WhatsApp messages, calls, recordings and notes for a person live together.
5. **Test before you send.** Every message, voice, and agent has a "send to me" / "call me" test.

## Accessibility & Inclusion

WCAG 2.2 AA for the dashboard (contrast, keyboard, focus, screen-reader labels). Hindi text must render correctly (Devanagari font fallback) in previews, inbox, and transcripts.
