import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, orgPath, q, type WaAccount } from "@/lib/api";

export const Route = createFileRoute("/_app/settings/")({ component: SettingsPage });

function SettingsPage() {
  return (
    <>
      <PageHeader title="Settings" description="Your WhatsApp numbers and AI keys." />
      <div className="space-y-10">
        <Numbers />
        <AiKeys />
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
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const config = useQuery(q.config());
  const list = useQuery(q.accounts());
  const refresh = () => qc.invalidateQueries({ queryKey: ["accounts"] });
  const add = useMutation({
    mutationFn: () => api(orgPath("/wa-accounts"), { method: "POST", body: { display_name: name } }),
    onSuccess: () => { setName(""); refresh(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const connect = useMutation({
    mutationFn: (id: string) => api(orgPath(`/wa-accounts/${id}/${config.data?.simulation ? "sim-connect" : "qr"}`), config.data?.simulation ? { method: "POST" } : {}),
    onSuccess: refresh,
    onError: (e) => toast.error((e as Error).message),
  });
  const speed = useMutation({
    mutationFn: ({ id, preset }: { id: string; preset: string }) => api(orgPath(`/wa-accounts/${id}`), { method: "PATCH", body: { speed_preset: preset } }),
    onSuccess: refresh,
  });
  const accounts = list.data?.accounts ?? [];
  return (
    <section aria-labelledby="wa-title" className="space-y-3">
      <div>
        <h2 id="wa-title" className="text-base font-semibold">WhatsApp numbers</h2>
        <p className="text-sm text-muted-foreground">Connect a number by scanning a QR code, like WhatsApp Web. WhatsApp can block numbers that send too much, so use a number you can afford to lose and keep the speed on Safe.</p>
      </div>
      {accounts.length > 0 ? (
        <ul className="divide-y rounded-lg border bg-card">
          {accounts.map((a: WaAccount) => (
            <li key={a.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{a.display_name ?? "WhatsApp"}</p>
                <p className="tabular text-sm text-muted-foreground">{a.phone_e164 ?? "Scan the QR code to link a phone"}</p>
              </div>
              <StatusBadge {...(accountStatus[a.status] ?? { tone: "neutral" as Tone, label: a.status })} />
              <label className="flex items-center gap-2 text-sm">
                <span className="text-muted-foreground">Speed</span>
                <select value={a.speed_preset} onChange={(e) => speed.mutate({ id: a.id, preset: e.target.value })} className="h-8 rounded-md border bg-background px-2 text-sm text-foreground">
                  <option value="safe">Safe</option><option value="normal">Normal</option><option value="fast">Fast (riskier)</option>
                </select>
              </label>
              {a.status !== "connected" ? <Button size="sm" variant="brand" disabled={connect.isPending} onClick={() => connect.mutate(a.id)}>Connect</Button> : null}
            </li>
          ))}
        </ul>
      ) : null}
      <form className="flex flex-wrap items-end gap-2" onSubmit={(e) => { e.preventDefault(); if (name.trim()) add.mutate(); }}>
        <div className="space-y-1.5">
          <Label htmlFor="wname">Add a number</Label>
          <Input id="wname" value={name} onChange={(e) => setName(e.target.value)} placeholder="Name it, like Sales" className="w-64" />
        </div>
        <Button type="submit" variant="outline" disabled={!name.trim() || add.isPending}><Plus /> Add</Button>
      </form>
    </section>
  );
}

const providers = [
  { id: "gemini", label: "Google Gemini", hint: "From aistudio.google.com" },
  { id: "openai", label: "OpenAI", hint: "From platform.openai.com" },
  { id: "anthropic", label: "Anthropic Claude", hint: "From console.anthropic.com" },
  { id: "sarvam", label: "Sarvam (voices)", hint: "From dashboard.sarvam.ai" },
];

function AiKeys() {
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
    <section aria-labelledby="keys-title" className="space-y-3">
      <div>
        <h2 id="keys-title" className="text-base font-semibold">AI keys</h2>
        <p className="text-sm text-muted-foreground">Needed only for AI phone agents. You pay the AI company directly at their price. We store the key encrypted and never show it again.</p>
      </div>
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
                {saved && editing !== p.id ? <Button size="sm" variant="ghost" onClick={() => confirm(`Remove the ${p.label} key?`) && remove.mutate(p.id)}>Remove</Button> : null}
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
    </section>
  );
}
