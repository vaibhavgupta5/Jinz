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
};
