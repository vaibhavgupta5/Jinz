// Design-review fixtures. Only used by `npm run dev:mock` (dev server, VITE_MOCK=1); stripped from production builds.
// Pretends to be a signed-in user and answers API calls with sample data so every screen can be inspected.
import { supabase } from "@/lib/supabase";

const iso = (minsAgo: number) => new Date(Date.now() - minsAgo * 60000).toISOString();
const ORG = "00000000-0000-0000-0000-000000000001";

const contacts = [
  ["Asha Verma", "+919810012345", ["Diwali", "vip"], "opted_in"],
  ["Rohit Mehta", "+919820023456", ["Diwali"], "opted_in"],
  ["Priya Nair", "+919830034567", ["Webinar"], "unknown"],
  ["Imran Qureshi", "+919840045678", ["Diwali", "Webinar"], "opted_in"],
  ["Sunita Rao", "+919850056789", [], "opted_out"],
  ["Kabir Singh", "+919860067890", ["vip"], "opted_in"],
].map(([name, phone, tags, wa], i) => ({ id: `c${i}`, name, phone_e164: phone, email: null, tags, wa_consent: wa }));

const conversations = [
  { id: "v1", contact_id: "c0", contact_name: "Asha Verma", phone_e164: "+919810012345", status: "open", unread_count: 2, last_message_at: iso(3), preview: "What is the price for the annual plan?", wa_consent: "opted_in", account_name: "Sales", contact_source: "csv", tags: ["Diwali", "vip"] },
  { id: "v2", contact_id: "c1", contact_name: "Rohit Mehta", phone_e164: "+919820023456", status: "open", unread_count: 0, last_message_at: iso(47), preview: "Thanks, I will check and let you know", wa_consent: "opted_in" },
  { id: "v3", contact_id: "c3", contact_name: "Imran Qureshi", phone_e164: "+919840045678", status: "open", unread_count: 1, last_message_at: iso(190), preview: "Can you call me tomorrow morning?", wa_consent: "opted_in" },
  { id: "v4", contact_id: "c5", contact_name: null, phone_e164: "+919860067890", status: "open", unread_count: 0, last_message_at: iso(60 * 26), preview: "Hello", wa_consent: "opted_in" },
];
const messages = [
  { id: "m1", direction: "out", body: "Hi Asha, our Diwali offer is live: 20% off all plans till Sunday.", status: "read", sent_by: "campaign", created_at: iso(60 * 5) },
  { id: "m2", direction: "in", body: "Looks good. What is the price for the annual plan?", status: "delivered", sent_by: "user", created_at: iso(12) },
  { id: "m3", direction: "in", body: "Also, is there a free trial?", status: "delivered", sent_by: "user", created_at: iso(3) },
];
const campaigns = [
  { id: "k1", name: "Diwali offer", status: "running", estimate_paise: 4800, spent_paise: 2100, sent: 210, failed: 6, pending: 264, skipped: 12, account_name: "Sales", account_status: "connected" },
  { id: "k2", name: "Webinar reminder", status: "completed", estimate_paise: 3200, spent_paise: 3090, sent: 309, failed: 11, pending: 0, skipped: 4, account_name: "Sales", account_status: "connected" },
  { id: "k3", name: "Feedback request", status: "paused", estimate_paise: 1500, spent_paise: 400, sent: 40, failed: 1, pending: 109, skipped: 0, account_name: "Sales", account_status: "connected" },
  { id: "k4", name: "New year greetings", status: "draft", estimate_paise: 6000, spent_paise: 0, sent: 0, failed: 0, pending: 0, skipped: 0, account_name: "Sales", account_status: "connected" },
];

const routes: [RegExp, (m: RegExpMatchArray) => unknown][] = [
  [/^\/config$/, () => ({})],
  [/^\/me$/, () => ({ user: { id: "u1", email: "vaibhav@example.com" }, orgs: [{ id: ORG, name: "Acme Ads", role: "owner" }] })],
  [/\/credits$/, () => ({ balance_paise: 125000, held_paise: 2700, available_paise: 122300 })],
  [/\/report$/, () => ({ contacts: 1284, messages_sent: 559, messages_failed: 17, spent_paise: 5590 })],
  [/\/wa-accounts$/, () => ({ accounts: [
    { id: "a1", display_name: "Sales", phone_e164: "+919900011122", status: "connected", speed_preset: "safe", daily_cap: 300, health_score: 96 },
    { id: "a2", display_name: "Support", phone_e164: null, status: "pending_qr", speed_preset: "safe", daily_cap: 300, health_score: 100 },
  ] })],
  [/\/conversations\/[^/]+\/messages$/, () => ({ messages })],
  [/\/contacts\/[^/]+\/notes$/, () => ({ notes: [{ id: "n1", body: "Interested in the annual plan. Follow up Friday.", created_at: iso(90) }] })],
  [/\/conversations(\?|$)/, () => ({ conversations })],
  [/\/flows\/f\d\/runs$/, () => ({ counts: { waiting: 3, running: 1, done: 40, stopped: 2 }, runs: [
    { id: "r1", node_id: "w", status: "waiting", wake_at: new Date(Date.now() + 3 * 3600000).toISOString(), note: null, steps: 3, name: "Asha Verma", phone: "+919810012345", started_at: iso(300), updated_at: iso(290) },
    { id: "r2", node_id: null, status: "done", wake_at: null, note: null, steps: 6, name: "Rohit Mehta", phone: "+919820023456", started_at: iso(1500), updated_at: iso(60) },
    { id: "r3", node_id: null, status: "stopped", wake_at: null, note: "They asked not to be messaged", steps: 2, name: null, phone: "+919850056789", started_at: iso(900), updated_at: iso(800) },
  ] })],
  [/\/flows\/f\d$/, () => ({ id: "f1", name: "Price enquiry follow-up", status: "draft", settings: {}, problems: [{ node_id: "no", message: "Send a message: write a message or pick a saved one." }],
    graph: { nodes: [
      { id: "t", type: "trigger_keyword", position: { x: 160, y: 0 }, data: { words: ["price", "rate"] } },
      { id: "s1", type: "send", position: { x: 160, y: 150 }, data: { body: "Hi {name:there}, our plans start at ₹499. Want the full list?" } },
      { id: "g", type: "tag", position: { x: 160, y: 300 }, data: { tag: "asked-price" } },
      { id: "w", type: "wait_reply", position: { x: 160, y: 450 }, data: { minutes: 1440 } },
      { id: "yes", type: "send", position: { x: -60, y: 630 }, data: { body: "Great! Here is the link: example.com/plans" } },
      { id: "no", type: "send", position: { x: 380, y: 630 }, data: { body: "" } },
      { id: "e", type: "end", position: { x: 160, y: 800 }, data: {} },
    ], edges: [
      { id: "1", source: "t", target: "s1" }, { id: "2", source: "s1", target: "g" }, { id: "3", source: "g", target: "w" },
      { id: "4", source: "w", target: "yes", sourceHandle: "replied" }, { id: "5", source: "w", target: "no", sourceHandle: "timeout" },
      { id: "6", source: "yes", target: "e" }, { id: "7", source: "no", target: "e" },
    ] } })],
  [/\/flows$/, () => ({ flows: [
    { id: "f1", name: "Price enquiry follow-up", status: "on", steps: 7, trigger: "When someone writes a word", active: 4, done: 40, updated_at: iso(120), problems: 0 },
    { id: "f2", name: "Diwali reminder", status: "draft", steps: 4, trigger: "At a date and time", active: 0, done: 0, updated_at: iso(60 * 30), problems: 2 },
  ] })],
  [/\/contacts\/c\d$/, () => ({
    contact: { id: "c0", name: "Asha Verma", phone_e164: "+919810012345", email: "asha@example.com", tags: ["Diwali", "vip"], fields: { city: "Pune" }, wa_consent: "opted_in", source: "csv", created_at: iso(60 * 24 * 3) },
    conversations: [{ id: "v1", account: "Sales" }],
    messages: [
      { direction: "in", body: "Also, is there a free trial?", status: "delivered", sent_by: "user", campaign: null, at: iso(3) },
      { direction: "out", body: "Hi Asha, our Diwali offer is live: 20% off all plans till Sunday.", status: "read", sent_by: "campaign", campaign: "Diwali offer", at: iso(300) },
    ],
    campaigns: [{ id: "k1", name: "Diwali offer", status: "sent", error: null }],
  })],
  [/\/campaigns\/k\d$/, () => ({
    campaign: { id: "k1", name: "Diwali offer", status: "running", body: "Hi {name:there}, Diwali offer: 20% off till Sunday.", tag: "Diwali",
      variants: [{ key: "A", body: "Hi {name:there}, Diwali offer: 20% off till Sunday." }, { key: "B", body: "Namaste {name:ji}! Diwali par 20% chhoot, Sunday tak." }], ab: { mode: "split" }, distribution: "even", name_fallback: "there",
      estimate_paise: 4800, spent_paise: 2100, created_at: iso(200),
      pacing: { preset: "batches", per_message_secs: [10, 30], batch_size: 100, batch_gap_min: 30, rest_every: null, rest_secs: [120, 300], spread_hours: null }, risk: "safe",
      retry: { mode: "auto", max_attempts: 3, delays_min: [15, 120, 720] }, schedule: {}, next_send_at: new Date(Date.now() + 25 * 60000).toISOString(), awaiting_winner: false, parent_id: null, specific_audience: null,
      numbers: [{ id: "a1", name: "Sales", status: "connected", phone: "+919900011122", health: 96 }, { id: "a3", name: "Offers", status: "connected", phone: "+919900033344", health: 92 }], account_status: "connected", account_name: "Sales" },
    counts: { sent: 210, failed: 6, pending: 264, uncertain: 1, skipped: 12 },
    variant_stats: [{ key: "A", sent: 105, replied: 11 }, { key: "B", sent: 105, replied: 17 }],
    recipients: [
      { contact_id: "c1", name: "Rohit Mehta", phone: "+919820023456", status: "failed", error: "Not on WhatsApp", error_kind: "permanent", variant: "A", attempts: 1, next_attempt_at: null, via: "Sales", at: iso(8) },
      { contact_id: "c2", name: null, phone: "+919830034567", status: "failed", error: "request timed out", error_kind: "transient", variant: "B", attempts: 4, next_attempt_at: null, via: "Offers", at: iso(20) },
      { contact_id: "c4", name: "Sunita Rao", phone: "+919850056789", status: "uncertain", error: "May have been sent: the service stopped while sending", error_kind: "uncertain", variant: "A", attempts: 1, next_attempt_at: null, via: "Sales", at: iso(30) },
      { contact_id: "c3", name: "Imran Qureshi", phone: "+919840045678", status: "pending", error: "request timed out", error_kind: "transient", variant: "B", attempts: 1, next_attempt_at: new Date(Date.now() + 50 * 60000).toISOString(), via: "Offers", at: iso(5) },
      { contact_id: "c0", name: "Asha Verma", phone: "+919810012345", status: "sent", error: null, error_kind: null, variant: "A", attempts: 1, next_attempt_at: null, via: "Sales", at: iso(10) },
    ],
  })],
  [/\/automations\/t\d$/, () => ({ id: "t1", name: "Price reply", status: "on", trigger: { type: "keyword", words: ["price", "rate"] }, steps: [{ type: "send", body: "Plans start at ₹499" }, { type: "wait", minutes: 1440 }, { type: "send", body: "Still interested?" }], runs: 42, active: 3 })],
  [/\/contacts(\?|$)/, () => ({ contacts, next: null })],
  [/\/campaigns$/, () => ({ campaigns })],
  [/\/automations$/, () => ({ automations: [
    { id: "t1", name: "Price reply", status: "on", trigger: { type: "keyword", words: ["price", "rate"] }, steps: [{ type: "send", body: "Plans start at ₹499" }, { type: "wait", minutes: 1440 }, { type: "send", body: "Still interested?" }], runs: 42 },
    { id: "t2", name: "Welcome new leads", status: "off", trigger: { type: "new_contact" }, steps: [{ type: "send", body: "Welcome!" }], runs: 0 },
  ] })],
  [/\/templates$/, () => ({ items: [{ id: "x1", name: "Diwali offer", body: "Hi {name:there}, {Diwali|festival} offer: 20% off till Sunday." }] })],
  [/\/quick-replies$/, () => ({ items: [{ id: "q1", name: "/thanks", body: "Thanks for writing to us!" }] })],
  [/\/provider-keys$/, () => ({ keys: [{ provider: "gemini", last4: "k29Q", status: "unknown" }] })],
  [/\/agents$/, () => ({ agents: [{ id: "g1", name: "Lead qualifier", language: "hinglish", greeting: "Namaste", instructions: "Be polite", knowledge: "", provider: "gemini", model: null, voice_id: null, version: 1, has_key: true }] })],
  [/\/agent-templates$/, () => ({ templates: [] })],
  [/\/calls$/, () => ({ calls: [] })],
  [/\/members$/, () => ({ members: [{ user_id: "u1", email: "vaibhav@example.com", role: "owner", status: "active" }, { user_id: "u2", email: "riya@example.com", role: "marketer", status: "active" }] })],
  [/\/compliance$/, () => ({ call_start: "09:00", call_end: "21:00", status: "incomplete" })],
  [/\/payments\/config$/, () => ({ payments_enabled: false })],
  [/\/admin\/orgs$/, () => ({ orgs: [
    { id: ORG, name: "Acme Ads", owner_email: "vaibhav@example.com", created_at: iso(60 * 24 * 9), members: 2, contacts: 1284, messages_sent: 559, balance_paise: 125000 },
    { id: "o2", name: "Bright Salon", owner_email: "owner@brightsalon.in", created_at: iso(60 * 24 * 2), members: 1, contacts: 210, messages_sent: 0, balance_paise: 0 },
  ] })],
  [/\/admin\/orgs\/[^/]+\/ledger$/, () => ({ entries: [{ type: "topup", amount_paise: 100000, balance_paise: 125000, source: "admin", note: "UPI ref 4821", at: iso(60 * 30) }] })],
  [/\/admin\/login$/, () => ({ token: "mock" })],
];

export function installMock() {
  const session = { access_token: "mock", refresh_token: "mock", expires_at: 9999999999, expires_in: 3600, token_type: "bearer", user: { id: "u1", email: "vaibhav@example.com" } };
  const auth = supabase.auth as unknown as Record<string, unknown>;
  auth.getSession = async () => ({ data: { session }, error: null });
  auth.signOut = async () => ({ error: null });
  auth.onAuthStateChange = () => ({ data: { subscription: { unsubscribe() {} } } });
  const real = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    const base = (import.meta.env.VITE_API_URL as string | undefined) ?? "http://localhost:8080";
    if (!url.startsWith(base)) return real(input, init);
    const path = url.slice(base.length).replace(/^\/orgs\/[^/]+/, (m) => (m.startsWith("/orgs/") ? m : m));
    for (const [re, fn] of routes) {
      const m = path.match(re);
      if (m) return new Response(JSON.stringify(fn(m)), { status: 200, headers: { "content-type": "application/json" } });
    }
    return new Response(JSON.stringify({}), { status: 200, headers: { "content-type": "application/json" } });
  };
}
