// Small API client. Until Supabase sign-in is wired (needs a real project), the token and
// workspace id come from env vars so the screens can be used against a local API.
const BASE = import.meta.env.VITE_API_URL ?? "http://localhost:8080";

export const devSession = {
  token: import.meta.env.VITE_DEV_TOKEN as string | undefined,
  orgId: import.meta.env.VITE_ORG_ID as string | undefined,
};

export class ApiError extends Error {
  status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

export async function api<T>(path: string, init: { method?: string; body?: unknown } = {}): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    method: init.method ?? "GET",
    headers: {
      "content-type": "application/json",
      ...(devSession.token ? { authorization: `Bearer ${devSession.token}` } : {}),
    },
    body: init.body === undefined ? undefined : JSON.stringify(init.body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(data.error ?? "Something went wrong. Please try again.", res.status);
  return data as T;
}

export function orgPath(rest: string): string {
  if (!devSession.orgId) throw new ApiError("No workspace selected. Set VITE_ORG_ID.", 0);
  return `/orgs/${devSession.orgId}${rest}`;
}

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
