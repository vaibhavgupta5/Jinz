import { supabase } from "@/lib/supabase";

// Small API client. Sends the signed-in user's Supabase token with every request.
const BASE = import.meta.env.VITE_API_URL ?? "http://localhost:8080";

/** The workspace the user is working in. Set once after sign-in by the app layout. */
let currentOrgId: string | null = null;
export function setCurrentOrg(id: string | null) {
  currentOrgId = id;
}

export class ApiError extends Error {
  status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

export async function api<T>(path: string, init: { method?: string; body?: unknown } = {}): Promise<T> {
  const { data } = await supabase.auth.getSession();
  const token = data.session?.access_token;
  let res: Response;
  try {
    res = await fetch(`${BASE}${path}`, {
      method: init.method ?? "GET",
      headers: {
        "content-type": "application/json",
        ...(token ? { authorization: `Bearer ${token}` } : {}),
      },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
    });
  } catch {
    throw new ApiError("We could not reach the server. Check your internet and try again.", 0);
  }
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(json.error ?? "Something went wrong. Please try again.", res.status);
  return json as T;
}

export function orgPath(rest: string): string {
  if (!currentOrgId) throw new ApiError("No workspace selected.", 0);
  return `/orgs/${currentOrgId}${rest}`;
}

export type Me = { user: { id: string; email: string | null }; orgs: { id: string; name: string; role: string }[] };

export type Contact = {
  id: string;
  name: string | null;
  phone_e164: string;
  email: string | null;
  tags: string[];
  wa_consent: "unknown" | "opted_in" | "opted_out";
};

export type CampaignRow = {
  id: string;
  name: string;
  status: string;
  estimate_paise: number;
  spent_paise: number;
  sent: number;
  failed: number;
  pending: number;
  skipped: number;
  account_name: string | null;
  account_status: string | null;
};

export type Conversation = {
  id: string;
  contact_id: string;
  contact_name: string | null;
  phone_e164: string;
  status: "open" | "closed";
  unread_count: number;
  last_message_at: string | null;
  preview: string | null;
  wa_consent: "unknown" | "opted_in" | "opted_out";
  account_name: string | null;
  contact_source: string | null;
  tags: string[];
};
export type Message = { id: string; direction: "in" | "out"; body: string | null; status: string; sent_by: string; created_at: string };
export type WaAccount = { id: string; display_name: string | null; phone_e164: string | null; status: string; speed_preset: "safe" | "normal" | "fast"; daily_cap: number; health_score: number; inbox_scope?: "known" | "all" };
export type Automation = { id: string; name: string; status: "draft" | "on" | "off"; trigger: { type: string; words?: string[]; match?: string }; steps: { type: string; body?: string; minutes?: number; tag?: string }[]; runs: number };
export type TextItem = { id: string; name: string; body: string };
export type Report = { contacts: number; messages_sent: number; messages_failed: number; spent_paise: number };
export type Balance = { balance_paise: number; held_paise: number; available_paise: number };

/** Shared query options so every page reads the same data the same way. */
export const q = {
  config: () => ({ queryKey: ["config"], queryFn: () => api<{ simulation: boolean }>("/config"), staleTime: Infinity }),
  accounts: () => ({ queryKey: ["accounts"], queryFn: () => api<{ accounts: WaAccount[] }>(orgPath("/wa-accounts")) }),
  report: () => ({ queryKey: ["report"], queryFn: () => api<Report>(orgPath("/report")) }),
  credits: () => ({ queryKey: ["credits"], queryFn: () => api<Balance>(orgPath("/credits")) }),
  templates: () => ({ queryKey: ["templates"], queryFn: () => api<{ items: TextItem[] }>(orgPath("/templates")) }),
  quick: () => ({ queryKey: ["quick"], queryFn: () => api<{ items: TextItem[] }>(orgPath("/quick-replies")) }),
  keys: () => ({ queryKey: ["keys"], queryFn: () => api<{ keys: { provider: string; last4: string; status: string }[] }>(orgPath("/provider-keys")) }),
  automations: () => ({ queryKey: ["automations"], queryFn: () => api<{ automations: Automation[] }>(orgPath("/automations")) }),
};

/** Short relative time for lists: "now", "5m", "3h", "12 Mar". */
export function timeAgo(iso: string | null): string {
  if (!iso) return "";
  const mins = Math.floor((Date.now() - new Date(iso).getTime()) / 60000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  if (mins < 60 * 24) return `${Math.floor(mins / 60)}h`;
  return new Intl.DateTimeFormat("en-IN", { day: "numeric", month: "short", timeZone: "Asia/Kolkata" }).format(new Date(iso));
}

export type Agent = { id: string; name: string; language: "hi" | "en" | "hinglish"; greeting: string; instructions: string; knowledge: string; provider: string; model: string | null; voice_id: string | null; version: number; has_key: boolean };
export type CallRow = { id: string; direction: string; from: string | null; to: string | null; handled_by: string | null; status: string; duration_sec: number | null; summary: string | null; outcome: string | null; cost_paise: number; created_at: string };
export type Member = { user_id: string; email: string | null; role: string; status: string };

export type ContactDetail = {
  contact: { id: string; name: string | null; phone_e164: string; email: string | null; tags: string[]; fields: Record<string, string>; wa_consent: Contact["wa_consent"]; source: string | null; created_at: string };
  conversations: { id: string; account: string }[];
  messages: { direction: "in" | "out"; body: string | null; status: string; sent_by: string; campaign: string | null; at: string }[];
  campaigns: { id: string; name: string; status: string; error: string | null }[];
};
export type CampaignDetail = {
  campaign: {
    id: string; name: string; status: string; body: string; tag: string | null; variants: { key: string; body: string }[] | null;
    ab: { mode: string; test_percent?: number } | null; distribution: string | null; name_fallback: string | null;
    estimate_paise: number; spent_paise: number; created_at: string;
    pacing: unknown; risk: string; retry: { mode: string; max_attempts: number; delays_min: number[] };
    schedule: { start_at?: string; window?: { days: number[]; from: string; to: string } };
    next_send_at: string | null; awaiting_winner: boolean | null; parent_id: string | null; specific_audience: number | null;
    numbers: { id: string; name: string | null; status: string; phone: string | null; health: number }[];
    account_status: "connected" | "partial" | "disconnected"; account_name: string | null;
  };
  counts: Record<string, number>;
  variant_stats: { key: string; sent: number; replied: number }[];
  recipients: { contact_id: string; name: string | null; phone: string; status: string; error: string | null; error_kind: string | null; variant: string | null; attempts: number; next_attempt_at: string | null; via: string | null; sent_text: string | null; at: string }[];
};

export const sourceLabel = (s: string | null): string => (s === "csv" ? "Uploaded file" : s === "whatsapp" ? "Messaged you first" : s === "paste" ? "Pasted list" : "Added by hand");

export type VoiceSetup = {
  own_key: boolean;
  can_call: boolean;
  rate_paise: number;
  ai_providers: string[];
  numbers: { id: string; e164: string; label: string | null }[];
  clips: { id: string; name: string; type: string | null; bytes: number | null; created_at: string }[];
};
export type VoiceCampaignRow = { id: string; name: string; status: string; source: string; note: string | null; spent_paise: number; estimate_paise: number; created_at: string; total: number; answered: number; missed: number; failed: number; waiting: number };
export type VoiceCampaignDetail = {
  campaign: { id: string; name: string; status: string; source: string; text: string | null; language: string; clip_name: string | null; tag: string | null; billing: string; window: { from: string; to: string } | null; note: string | null; spent_paise: number; estimate_paise: number; created_at: string };
  counts: Record<string, number>;
  calls: { id: string; name: string | null; to: string | null; status: string; duration_sec: number | null; cost_paise: number; error: string | null; outcome: string | null; at: string }[];
};

/** Upload a recording. The file itself is the request body. */
export async function uploadClip(file: File): Promise<{ id: string; name: string }> {
  const { data } = await supabase.auth.getSession();
  const token = data.session?.access_token;
  const res = await fetch(`${BASE}${orgPath(`/voice/clips?name=${encodeURIComponent(file.name.replace(/\.[^.]+$/, ""))}`)}`, {
    method: "POST",
    headers: { "content-type": "application/octet-stream", ...(token ? { authorization: `Bearer ${token}` } : {}) },
    body: file,
  }).catch(() => null);
  if (!res) throw new ApiError("We could not reach the server. Check your internet and try again.", 0);
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(json.error ?? "Could not upload that file.", res.status);
  return json;
}
