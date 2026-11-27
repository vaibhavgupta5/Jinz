import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { LogOut, Plus, ShieldCheck } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { Toolbar } from "@/components/app/toolbar";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { ApiError } from "@/lib/api";
import { formatIST, formatNumber, formatPaise } from "@/lib/format";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/admin")({ component: AdminPage });

const BASE = import.meta.env.VITE_API_URL ?? "http://localhost:8080";
const KEY = "jinz-admin-token";
const getToken = () => { try { return sessionStorage.getItem(KEY); } catch { return null; } };

async function adminApi<T>(path: string, init: { method?: string; body?: unknown } = {}): Promise<T> {
  const token = getToken();
  let res: Response;
  try {
    res = await fetch(`${BASE}${path}`, {
      method: init.method ?? "GET",
      headers: { "content-type": "application/json", ...(token ? { "x-admin-token": token } : {}) },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
    });
  } catch {
    throw new ApiError("We could not reach the server.", 0);
  }
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(json.error ?? "Something went wrong.", res.status);
  return json as T;
}

type Org = { id: string; name: string; owner_email: string | null; created_at: string; members: number; contacts: number; messages_sent: number; balance_paise: number };
type Entry = { type: string; amount_paise: number; balance_paise: number; source: string | null; note: string | null; at: string };

function AdminPage() {
  const [authed, setAuthed] = useState(!!getToken());
  return authed ? <Console onLogout={() => { try { sessionStorage.removeItem(KEY); } catch { /* ignore */ } setAuthed(false); }} /> : <Gate onIn={() => setAuthed(true)} />;
}

function Gate({ onIn }: { onIn: () => void }) {
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const r = await adminApi<{ token: string }>("/admin/login", { method: "POST", body: { password } });
      try { sessionStorage.setItem(KEY, r.token); } catch { /* ignore */ }
      onIn();
    } catch (err) {
      const e2 = err as ApiError;
      setError(e2.status === 404 ? "The admin side is switched off on this server." : e2.status === 401 ? "That password is not right." : e2.message);
    }
    setBusy(false);
  }
  return (
    <div className="flex min-h-svh items-center justify-center bg-muted/40 p-6">
      <form onSubmit={submit} className="w-full max-w-sm space-y-5 rounded-xl border bg-card p-7 shadow-sm">
        <div className="flex items-center gap-2.5">
          <span className="flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground" aria-hidden><ShieldCheck className="size-5" /></span>
          <div>
            <h1 className="text-lg font-semibold leading-tight">Platform admin</h1>
            <p className="text-sm text-muted-foreground">For Jinz staff only.</p>
          </div>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="apw">Admin password</Label>
          <Input id="apw" type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} className="h-10" />
        </div>
        {error ? <p role="alert" className="rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive">{error}</p> : null}
        <Button type="submit" size="lg" className="w-full" disabled={busy || !password}>{busy ? "Checking…" : "Open admin"}</Button>
      </form>
    </div>
  );
}

function Console({ onLogout }: { onLogout: () => void }) {
  const [search, setSearch] = useState("");
  const [target, setTarget] = useState<Org | null>(null);
  const [history, setHistory] = useState<Org | null>(null);
  const orgs = useQuery({
    queryKey: ["admin-orgs"],
    queryFn: () => adminApi<{ orgs: Org[] }>("/admin/orgs"),
    retry: false,
  });
  if (orgs.error && (orgs.error as ApiError).status === 401) { onLogout(); }
  const s = search.trim().toLowerCase();
  const rows = (orgs.data?.orgs ?? []).filter((o) => !s || o.name.toLowerCase().includes(s) || (o.owner_email ?? "").toLowerCase().includes(s));
  const total = (orgs.data?.orgs ?? []).reduce((n, o) => n + o.balance_paise, 0);

  return (
    <div className="min-h-svh bg-background">
      <header className="flex h-14 items-center gap-3 border-b px-6">
        <span className="flex size-7 items-center justify-center rounded-md bg-brand text-sm font-bold text-brand-foreground" aria-hidden>J</span>
        <span className="text-sm font-semibold">Jinz admin</span>
        <Button variant="ghost" size="sm" className="ml-auto" onClick={onLogout}><LogOut /> Log out</Button>
      </header>
      <main className="mx-auto max-w-[1200px] px-6 py-8">
        <PageHeader title="Workspaces" description="Add credits by hand after a client pays you. Every change is recorded with your note." />
        <dl className="mb-6 grid grid-cols-3 divide-x overflow-hidden rounded-lg border bg-card">
          {[["Workspaces", formatNumber(orgs.data?.orgs.length ?? 0)], ["Credits held by clients", formatPaise(total)], ["Messages sent", formatNumber((orgs.data?.orgs ?? []).reduce((n, o) => n + o.messages_sent, 0))]].map(([k, v]) => (
            <div key={k} className="px-5 py-4"><dt className="text-sm text-muted-foreground">{k}</dt><dd className="tabular mt-1 text-xl font-semibold">{v}</dd></div>
          ))}
        </dl>
        <Toolbar value={search} onChange={setSearch} label="Search workspaces" placeholder="Search workspace or owner email…" />
        {orgs.isError ? <p role="alert" className="text-sm text-destructive">{(orgs.error as Error).message}</p> : (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Workspace</TableHead><TableHead>Created</TableHead>
                <TableHead className="text-right">Contacts</TableHead><TableHead className="text-right">Sent</TableHead>
                <TableHead className="text-right">Credits</TableHead><TableHead><span className="sr-only">Actions</span></TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((o) => (
                <TableRow key={o.id}>
                  <TableCell><span className="block font-medium">{o.name}</span><span className="block text-xs text-muted-foreground">{o.owner_email ?? "No owner"} · {o.members} {o.members === 1 ? "member" : "members"}</span></TableCell>
                  <TableCell className="tabular text-muted-foreground">{formatIST(o.created_at)}</TableCell>
                  <TableCell className="tabular text-right">{formatNumber(o.contacts)}</TableCell>
                  <TableCell className="tabular text-right">{formatNumber(o.messages_sent)}</TableCell>
                  <TableCell className={cn("tabular text-right font-medium", o.balance_paise === 0 && "text-muted-foreground")}>{formatPaise(o.balance_paise)}</TableCell>
                  <TableCell className="text-right">
                    <span className="inline-flex gap-1">
                      <Button size="sm" variant="ghost" onClick={() => setHistory(o)}>History</Button>
                      <Button size="sm" variant="brand" onClick={() => setTarget(o)}><Plus /> Credits</Button>
                    </span>
                  </TableCell>
                </TableRow>
              ))}
              {rows.length === 0 && !orgs.isLoading ? <TableRow><TableCell colSpan={6} className="py-10 text-center text-muted-foreground">No workspaces match.</TableCell></TableRow> : null}
            </TableBody>
          </Table>
        )}
      </main>
      <CreditDialog org={target} onClose={() => setTarget(null)} />
      <HistoryDialog org={history} onClose={() => setHistory(null)} />
    </div>
  );
}

function CreditDialog({ org, onClose }: { org: Org | null; onClose: () => void }) {
  const qc = useQueryClient();
  const [sign, setSign] = useState<1 | -1>(1);
  const [rupees, setRupees] = useState("");
  const [note, setNote] = useState("");
  const amount = Number(rupees);
  const valid = Number.isInteger(amount) && amount > 0 && amount <= 100000 && note.trim().length >= 3;
  const after = org ? org.balance_paise + sign * amount * 100 : 0;
  const save = useMutation({
    mutationFn: () => adminApi<{ balance_paise: number }>(`/admin/orgs/${org!.id}/credits`, { method: "POST", body: { amount_rupees: sign * amount, note } }),
    onSuccess: (r) => { toast.success(`New balance ${formatPaise(r.balance_paise)}`); qc.invalidateQueries({ queryKey: ["admin-orgs"] }); setRupees(""); setNote(""); setSign(1); onClose(); },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog open={!!org} onOpenChange={(o) => { if (!o) onClose(); }}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{sign === 1 ? "Add credits" : "Remove credits"} for {org?.name}</DialogTitle>
          <DialogDescription>Current balance {org ? formatPaise(org.balance_paise) : ""}. The client sees the change straight away.</DialogDescription>
        </DialogHeader>
        <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); if (valid) save.mutate(); }}>
          <div role="group" aria-label="Add or remove" className="grid grid-cols-2 rounded-lg bg-muted p-1 text-sm">
            {([[1, "Add"], [-1, "Remove"]] as const).map(([v, l]) => (
              <button key={l} type="button" aria-pressed={sign === v} onClick={() => setSign(v)} className={cn("rounded-md py-1.5 font-medium transition-colors", sign === v ? "bg-background shadow-sm" : "text-muted-foreground hover:text-foreground")}>{l}</button>
            ))}
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="amt">Amount in rupees</Label>
            <Input id="amt" type="number" inputMode="numeric" min={1} max={100000} step={1} value={rupees} onChange={(e) => setRupees(e.target.value)} placeholder="1000" className="h-10" />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="note">Reason or payment reference</Label>
            <Input id="note" value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} placeholder="UPI ref 4821, paid on 28 Nov" className="h-10" />
          </div>
          {valid ? <p className="tabular rounded-md bg-muted px-3 py-2 text-sm">New balance will be <strong>{formatPaise(after)}</strong>{after < 0 ? " (not allowed)" : ""}.</p> : null}
          <Button type="submit" variant="brand" size="lg" className="w-full" disabled={!valid || after < 0 || save.isPending}>{save.isPending ? "Saving…" : sign === 1 ? "Add credits" : "Remove credits"}</Button>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function HistoryDialog({ org, onClose }: { org: Org | null; onClose: () => void }) {
  const led = useQuery({ queryKey: ["admin-ledger", org?.id], queryFn: () => adminApi<{ entries: Entry[] }>(`/admin/orgs/${org!.id}/ledger`), enabled: !!org });
  const label: Record<string, string> = { admin: "Added by admin", payment: "Online payment", campaign: "Campaign", call: "Call" };
  return (
    <Dialog open={!!org} onOpenChange={(o) => { if (!o) onClose(); }}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Credit history: {org?.name}</DialogTitle>
          <DialogDescription>Latest 50 changes, newest first.</DialogDescription>
        </DialogHeader>
        <div className="max-h-96 overflow-y-auto">
          {(led.data?.entries ?? []).length === 0 && !led.isLoading ? <p className="py-6 text-center text-sm text-muted-foreground">No credit changes yet.</p> : (
            <ul className="divide-y">
              {led.data?.entries.map((e, i) => (
                <li key={i} className="flex items-center gap-3 py-2.5 text-sm">
                  <div className="min-w-0 flex-1">
                    <p className="font-medium">{(e.source && label[e.source]) ?? e.type}{e.note ? <span className="font-normal text-muted-foreground"> · {e.note}</span> : null}</p>
                    <p className="text-xs text-muted-foreground">{formatIST(e.at)}</p>
                  </div>
                  <span className={cn("tabular font-medium", e.amount_paise < 0 && "text-destructive")}>{e.amount_paise > 0 ? "+" : ""}{formatPaise(e.amount_paise)}</span>
                  <span className="tabular w-20 text-right text-xs text-muted-foreground">{formatPaise(e.balance_paise)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
