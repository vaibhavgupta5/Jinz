import { useConfirm } from "@/components/app/confirm";
import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { SettingsSection } from "@/components/app/settings-section";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, orgPath, q, type Member, type WaAccount } from "@/lib/api";

export const Route = createFileRoute("/_app/settings/")({ component: SettingsPage });

const nav = [["numbers", "WhatsApp numbers"], ["team", "Team"], ["calling", "Calling rules"], ["ai-keys", "AI keys"]] as const;

function SettingsPage() {
  return (
    <>
      <PageHeader title="Settings" description="Your WhatsApp numbers, team, calling rules and AI keys." />
      <div className="grid gap-10 lg:grid-cols-[11rem_minmax(0,1fr)]">
        <nav aria-label="Settings sections" className="hidden lg:block">
          <ul className="sticky top-24 space-y-0.5 text-sm">
            {nav.map(([id, label]) => (
              <li key={id}><a href={`#${id}`} className="block rounded-md px-3 py-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground">{label}</a></li>
            ))}
          </ul>
        </nav>
        <div className="min-w-0 max-w-3xl">
          <Numbers />
          <Team />
          <CallingRules />
          <AiKeys />
        </div>
      </div>
    </>
  );
}

const accountStatus: Record<string, { tone: Tone; label: string }> = {
  connected: { tone: "success", label: "Connected" },
  pending_qr: { tone: "warning", label: "Not connected yet" },
  reconnecting: { tone: "warning", label: "Reconnecting" },
  logged_out: { tone: "danger", label: "Logged out" },
  banned_suspected: { tone: "danger", label: "Possible block" },
};

function Numbers() {
  const ask = useConfirm();
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const [connecting, setConnecting] = useState<WaAccount | null>(null);
  const list = useQuery(q.accounts());
  const refresh = () => qc.invalidateQueries({ queryKey: ["accounts"] });
  const add = useMutation({
    mutationFn: () => api<{ id: string }>(orgPath("/wa-accounts"), { method: "POST", body: { display_name: name } }),
    onSuccess: () => { setName(""); refresh(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const speed = useMutation({
    mutationFn: ({ id, preset, scope }: { id: string; preset?: string; scope?: string }) => api(orgPath(`/wa-accounts/${id}`), { method: "PATCH", body: { speed_preset: preset, inbox_scope: scope } }),
    onSuccess: refresh,
  });
  const logout = useMutation({
    mutationFn: (id: string) => api(orgPath(`/wa-accounts/${id}/logout`), { method: "POST" }),
    onSuccess: () => { refresh(); toast.success("Disconnecting this number"); },
  });
  const accounts = list.data?.accounts ?? [];
  return (
    <SettingsSection id="numbers" title="WhatsApp numbers" description="Link a number by scanning a QR code, like WhatsApp Web. WhatsApp can block numbers that send too much, so use a number you can afford to lose and keep the speed on Safe.">
      {accounts.length > 0 ? (
        <ul className="divide-y overflow-hidden rounded-xl border bg-card">
          {accounts.map((a: WaAccount) => (
            <li key={a.id}>
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3.5">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm font-medium">{a.display_name ?? "WhatsApp"}</p>
                  <p className="tabular text-sm text-muted-foreground">{a.phone_e164 ?? "Not linked to a phone yet"}</p>
                </div>
                <StatusBadge {...(accountStatus[a.status] ?? { tone: "neutral" as Tone, label: a.status })} />
                {a.status === "connected" ? (
                  <Button size="sm" variant="outline" onClick={() => ask(`You can link ${a.display_name ?? "this number"} again later by scanning a new code.`, { title: `Disconnect ${a.display_name ?? "this number"}?`, confirmLabel: "Disconnect" }).then((ok) => ok && logout.mutate(a.id))}>Disconnect</Button>
                ) : (
                  <Button size="sm" variant="brand" onClick={() => setConnecting(a)}>Connect</Button>
                )}
              </div>
              <div className="grid gap-3 border-t bg-muted/40 px-4 py-3 sm:grid-cols-2">
                <label className="space-y-1.5 text-sm">
                  <span className="block text-muted-foreground">Sending speed</span>
                  <select value={a.speed_preset} onChange={(e) => speed.mutate({ id: a.id, preset: e.target.value })} className="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground">
                    <option value="safe">Safe</option><option value="normal">Normal</option><option value="fast">Fast (riskier)</option>
                  </select>
                </label>
                <label className="space-y-1.5 text-sm">
                  <span className="block text-muted-foreground">Inbox shows</span>
                  <select value={a.inbox_scope ?? "known"} onChange={(e) => speed.mutate({ id: a.id, scope: e.target.value })} className="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground">
                    <option value="known">Only people I messaged</option><option value="all">Everyone who writes</option>
                  </select>
                </label>
              </div>
            </li>
          ))}
        </ul>
      ) : null}
      <form className="flex flex-wrap items-end gap-2" onSubmit={(e) => { e.preventDefault(); if (name.trim()) add.mutate(); }}>
        <div className="space-y-2">
          <Label htmlFor="wname">Add a number</Label>
          <Input id="wname" value={name} onChange={(e) => setName(e.target.value)} placeholder="A name, like Sales" className="w-64" />
        </div>
        <Button type="submit" variant="outline" disabled={!name.trim() || add.isPending}><Plus /> Add</Button>
      </form>
      <ConnectDialog account={connecting} onClose={() => { setConnecting(null); refresh(); }} />
    </SettingsSection>
  );
}

/** Shows the QR code and waits until the phone has scanned it. */
function ConnectDialog({ account, onClose }: { account: WaAccount | null; onClose: () => void }) {
  const state = useQuery({
    queryKey: ["qr", account?.id],
    queryFn: () => api<{ status: string; qr: string | null }>(orgPath(`/wa-accounts/${account!.id}/qr`)),
    enabled: !!account,
    refetchInterval: 2000,
    staleTime: 0,
    gcTime: 0,
  });
  const connected = state.data?.status === "connected";
  return (
    <Dialog open={!!account} onOpenChange={(o) => { if (!o) onClose(); }}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{connected ? "Connected" : `Link ${account?.display_name ?? "your number"}`}</DialogTitle>
          <DialogDescription>{connected ? "This number is ready to send and receive." : "Scan this code with the phone that has the WhatsApp number."}</DialogDescription>
        </DialogHeader>
        {connected ? (
          <Button variant="brand" onClick={onClose}>Done</Button>
        ) : (
          <div className="grid gap-5 sm:grid-cols-[auto_1fr] sm:items-center">
            <div className="flex size-48 items-center justify-center rounded-lg border bg-white p-3" aria-live="polite">
              {state.data?.qr ? <QRCodeSVG value={state.data.qr} size={168} level="M" /> : <span className="text-center text-sm text-neutral-500">{state.isError ? "Could not get a code. Retrying…" : "Getting your code…"}</span>}
            </div>
            <ol className="list-decimal space-y-2 pl-5 text-sm text-muted-foreground">
              <li>Open WhatsApp on your phone.</li>
              <li>Tap <strong className="font-medium text-foreground">Settings</strong>, then <strong className="font-medium text-foreground">Linked devices</strong>.</li>
              <li>Tap <strong className="font-medium text-foreground">Link a device</strong> and point the camera here.</li>
            </ol>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}

const providers = [
  { id: "gemini", label: "Google Gemini", hint: "From aistudio.google.com" },
  { id: "openai", label: "OpenAI", hint: "From platform.openai.com" },
  { id: "anthropic", label: "Anthropic Claude", hint: "From console.anthropic.com" },
  { id: "sarvam", label: "Sarvam (voices)", hint: "From dashboard.sarvam.ai" },
];

function AiKeys() {
  const ask = useConfirm();
  const qc = useQueryClient();
  const keys = useQuery(q.keys());
  const [editing, setEditing] = useState<string | null>(null);
  const [value, setValue] = useState("");
  const save = useMutation({
    mutationFn: (p: string) => api(orgPath(`/provider-keys/${p}`), { method: "PUT", body: { key: value } }),
    onSuccess: () => { setEditing(null); setValue(""); qc.invalidateQueries({ queryKey: ["keys"] }); toast.success("Key saved"); },
    onError: (e) => toast.error((e as Error).message),
  });
  const remove = useMutation({ mutationFn: (p: string) => api(orgPath(`/provider-keys/${p}`), { method: "DELETE" }), onSuccess: () => qc.invalidateQueries({ queryKey: ["keys"] }) });
  return (
    <SettingsSection id="ai-keys" title="AI keys" description="Your own key lets AI write your call messages (Gemini, OpenAI or Claude). You pay that company directly at their price. We store the key encrypted and never show it again.">
      <ul className="divide-y rounded-lg border bg-card">
        {providers.map((p) => {
          const saved = keys.data?.keys.find((k) => k.provider === p.id);
          return (
            <li key={p.id} className="px-4 py-3">
              <div className="flex flex-wrap items-center gap-3">
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium">{p.label}</p>
                  <p className="text-sm text-muted-foreground">{saved ? <span className="tabular">Saved key ending in {saved.last4}</span> : p.hint}</p>
                </div>
                {editing !== p.id ? <Button size="sm" variant="outline" onClick={() => { setEditing(p.id); setValue(""); }}>{saved ? "Replace" : "Add key"}</Button> : null}
                {saved && editing !== p.id ? <Button size="sm" variant="ghost" onClick={() => ask("AI agents that use it will stop working until you add a key again.", { title: `Remove the ${p.label} key?`, confirmLabel: "Remove key" }).then((ok) => ok && remove.mutate(p.id))}>Remove</Button> : null}
              </div>
              {editing === p.id ? (
                <form className="mt-3 flex gap-2" onSubmit={(e) => { e.preventDefault(); save.mutate(p.id); }}>
                  <Input type="password" autoComplete="off" value={value} onChange={(e) => setValue(e.target.value)} aria-label={`${p.label} key`} placeholder="Paste your key" />
                  <Button type="submit" variant="brand" disabled={value.trim().length < 8 || save.isPending}>Save</Button>
                  <Button type="button" variant="ghost" onClick={() => setEditing(null)}>Cancel</Button>
                </form>
              ) : null}
            </li>
          );
        })}
      </ul>
    </SettingsSection>
  );
}

function Team() {
  const qc = useQueryClient();
  const members = useQuery({ queryKey: ["members"], queryFn: () => api<{ members: Member[] }>(orgPath("/members")) });
  const [email, setEmail] = useState("");
  const [role, setRole] = useState("agent");
  const [link, setLink] = useState<string | null>(null);
  const invite = useMutation({
    mutationFn: () => api<{ token: string }>(orgPath("/invites"), { method: "POST", body: { email, role } }),
    onSuccess: (r) => { setLink(`${window.location.origin}/login?invite=${r.token}`); setEmail(""); },
    onError: (e) => toast.error((e as Error).message),
  });
  const change = useMutation({
    mutationFn: ({ id, r }: { id: string; r: string }) => api(orgPath(`/members/${id}`), { method: "PATCH", body: { role: r } }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["members"] }),
    onError: (e) => toast.error((e as Error).message),
  });
  const labels: Record<string, string> = { owner: "Owner", admin: "Admin", marketer: "Marketer", agent: "Support agent" };
  return (
    <SettingsSection id="team" title="Team" description="Support agents can use the inbox and contacts. Marketers can also run campaigns. Admins can change settings.">
      <ul className="divide-y rounded-lg border bg-card">
        {(members.data?.members ?? []).map((m) => (
          <li key={m.user_id} className="flex items-center gap-3 px-4 py-2.5">
            <span className="min-w-0 flex-1 truncate text-sm">{m.email ?? m.user_id}</span>
            {m.role === "owner" ? <span className="text-sm text-muted-foreground">Owner</span> : (
              <select aria-label={`Role for ${m.email ?? "member"}`} value={m.role} onChange={(e) => change.mutate({ id: m.user_id, r: e.target.value })} className="h-8 rounded-md border bg-background px-2 text-sm text-foreground">
                {["admin", "marketer", "agent"].map((r) => <option key={r} value={r}>{labels[r]}</option>)}
              </select>
            )}
          </li>
        ))}
      </ul>
      <form className="flex flex-wrap items-end gap-2" onSubmit={(e) => { e.preventDefault(); if (email.trim()) invite.mutate(); }}>
        <div className="space-y-2"><Label htmlFor="iem">Invite by email</Label><Input id="iem" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="teammate@company.com" className="w-64" /></div>
        <select aria-label="Role" value={role} onChange={(e) => setRole(e.target.value)} className="h-10 rounded-md border bg-background px-2 text-sm text-foreground">
          {["admin", "marketer", "agent"].map((r) => <option key={r} value={r}>{labels[r]}</option>)}
        </select>
        <Button type="submit" variant="outline" disabled={!email.trim() || invite.isPending}>Create invite link</Button>
      </form>
      {link ? <p role="status" className="break-all rounded-md bg-muted px-3 py-2 text-sm">Send this link to them (it works once): <span className="tabular font-medium">{link}</span></p> : null}
    </SettingsSection>
  );
}

function CallingRules() {
  const qc = useQueryClient();
  const profile = useQuery({ queryKey: ["compliance"], queryFn: () => api<Record<string, string | null>>(orgPath("/compliance")) });
  const [f, setF] = useState<Record<string, string> | null>(null);
  const v = f ?? Object.fromEntries(Object.entries(profile.data ?? {}).map(([k, x]) => [k, x ?? ""]));
  const set = (k: string, x: string) => setF({ ...v, [k]: x });
  const save = useMutation({
    mutationFn: () => api(orgPath("/compliance"), { method: "PUT", body: v }),
    onSuccess: () => { setF(null); qc.invalidateQueries({ queryKey: ["compliance"] }); toast.success("Saved"); },
    onError: (e) => toast.error((e as Error).message),
  });
  const field = (k: string, label: string, ph = "") => (
    <div className="space-y-2"><Label htmlFor={`c-${k}`}>{label}</Label><Input id={`c-${k}`} value={v[k] ?? ""} onChange={(e) => set(k, e.target.value)} placeholder={ph} /></div>
  );
  return (
    <SettingsSection id="calling" title="Calling rules" description="Indian rules limit marketing calls. Fill in your business details and the hours you are allowed to call. Calls outside 9:00 AM to 9:00 PM are never allowed.">
      <form className="grid gap-x-4 gap-y-5 sm:grid-cols-2" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
        {field("legal_name", "Registered business name")}
        {field("gstin", "GST number")}
        {field("dlt_entity_id", "DLT entity ID", "From your telecom DLT registration")}
        {field("address", "Business address")}
        <div className="space-y-2"><Label htmlFor="c-s">Call from</Label><Input id="c-s" type="time" value={v.call_start ?? "09:00"} onChange={(e) => set("call_start", e.target.value)} /></div>
        <div className="space-y-2"><Label htmlFor="c-e">Call until</Label><Input id="c-e" type="time" value={v.call_end ?? "21:00"} onChange={(e) => set("call_end", e.target.value)} /></div>
        <div className="sm:col-span-2 flex items-center gap-3">
          <Button type="submit" variant="brand" disabled={save.isPending}>Save</Button>
          <span className="text-sm text-muted-foreground">Status: {v.status === "submitted" ? "details added" : "details missing"}</span>
        </div>
      </form>
    </SettingsSection>
  );
}
