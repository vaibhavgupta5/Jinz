import { useConfirm } from "@/components/app/confirm";
import { useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Copy, Pause, Play, Square } from "lucide-react";
import { toast } from "sonner";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type CampaignDetail } from "@/lib/api";
import { campaignStatus } from "@/lib/campaign";
import { formatIST, formatNumber, formatPaise } from "@/lib/format";
import { presetInfo, type Pacing } from "@/lib/pacing";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/campaigns/$id")({ component: CampaignPage });

const recipientTone: Record<string, { tone: Tone; label: string }> = {
  sent: { tone: "success", label: "Sent" },
  failed: { tone: "danger", label: "Failed" },
  pending: { tone: "info", label: "Waiting" },
  sending: { tone: "info", label: "Sending" },
  uncertain: { tone: "warning", label: "May have been sent" },
  held: { tone: "neutral", label: "Not in the test" },
  skipped: { tone: "neutral", label: "Skipped" },
};
const kindLabel: Record<string, string> = { permanent: "Cannot be delivered", transient: "Network or timeout", unknown: "Unclear error", uncertain: "Service stopped while sending" };

function CampaignPage() {
  const ask = useConfirm();
  const { id } = Route.useParams();
  const qc = useQueryClient();
  const navigate = useNavigate();
  const [filter, setFilter] = useState("all");
  const [kinds, setKinds] = useState<string[]>(["transient", "unknown"]);
  const detail = useQuery({ queryKey: ["campaign", id], queryFn: () => api<CampaignDetail>(orgPath(`/campaigns/${id}`)), refetchInterval: 4000 });
  const refresh = () => Promise.all([qc.invalidateQueries({ queryKey: ["campaign", id] }), qc.invalidateQueries({ queryKey: ["campaigns"] }), qc.invalidateQueries({ queryKey: ["credits"] })]);
  const act = useMutation({
    mutationFn: (what: "launch" | "stop" | "pause" | "resume") => api(orgPath(`/campaigns/${id}/${what}`), { method: "POST" }),
    onSuccess: refresh,
    onError: (e) => toast.error((e as Error).message),
  });
  const retry = useMutation({
    mutationFn: () => api<{ queued: number }>(orgPath(`/campaigns/${id}/retry`), { method: "POST", body: { kinds } }),
    onSuccess: async (r) => { toast.success(`${r.queued} ${r.queued === 1 ? "person" : "people"} back in line`); await refresh(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const winner = useMutation({
    mutationFn: (variant: string) => api<{ queued: number }>(orgPath(`/campaigns/${id}/winner`), { method: "POST", body: { variant } }),
    onSuccess: async (r) => { toast.success(`Sending to the other ${r.queued} people`); await refresh(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const clone = useMutation({
    mutationFn: (mode: string) => api<{ id: string }>(orgPath(`/campaigns/${id}/clone`), { method: "POST", body: { mode } }),
    onSuccess: async (r) => { await qc.invalidateQueries({ queryKey: ["campaigns"] }); toast.success("Copy saved as a draft"); navigate({ to: "/campaigns/new", search: { edit: r.id } }); },
    onError: (e) => toast.error((e as Error).message),
  });

  if (detail.isError) return <p role="alert" className="text-sm text-destructive">{(detail.error as Error).message}</p>;
  const d = detail.data;
  if (!d) return <p className="text-sm text-muted-foreground">Loading…</p>;
  const c = d.campaign;
  const n = (s: string) => d.counts[s] ?? 0;
  const status = campaignStatus({ status: c.status, pending: n("pending"), account_status: c.account_status === "disconnected" ? "disconnected" : "connected" });
  const rows = d.recipients.filter((r) => filter === "all" || r.status === filter);
  const retryable = (k: string) => d.recipients.filter((r) => ["failed", "uncertain"].includes(r.status) && r.error_kind === k).length;
  const cannot = d.recipients.filter((r) => r.status === "failed" && r.error_kind === "permanent").length;
  const waitingRetry = d.recipients.filter((r) => r.status === "pending" && r.next_attempt_at).length;
  const pacing = c.pacing as Pacing;
  const variants = c.variants ?? [];
  const nextAt = c.next_send_at && new Date(c.next_send_at).getTime() > Date.now() ? c.next_send_at : null;
  const small = d.variant_stats.some((v) => v.sent < 500);

  const total = Object.values(d.counts).reduce((a, b) => a + b, 0);
  const done = n("sent") + n("failed") + n("skipped");
  const bar: [string, number, string][] = [
    ["Sent", n("sent"), "bg-success"],
    ["May have been sent", n("uncertain"), "bg-warning"],
    ["Failed", n("failed"), "bg-destructive"],
    ["Waiting", n("pending") + n("sending") + n("held"), "bg-muted-foreground/25"],
  ];
  const tabs: [string, string, number][] = [
    ["all", "All", total], ["sent", "Sent", n("sent")], ["failed", "Failed", n("failed")], ["pending", "Waiting", n("pending") + n("sending")], ["uncertain", "Unsure", n("uncertain")], ["skipped", "Skipped", n("skipped")],
  ];
  const needsAttention = d.recipients.some((r) => ["failed", "uncertain"].includes(r.status));
  const settings: [string, string][] = [
    ["Sending to", c.specific_audience !== null ? `${c.specific_audience} chosen people` : c.tag ? `People tagged ${c.tag}` : "Everyone"],
    ["Numbers", c.numbers.map((x) => `${x.name ?? "WhatsApp"}${x.status !== "connected" ? " (not connected)" : ""}`).join(", ") || "—"],
    ["Speed", `${presetInfo[pacing.preset]?.title ?? "Custom"}${c.risk !== "safe" ? " (faster than Safe)" : ""}`],
    ["If a message fails", c.retry.mode === "auto" ? `Retried up to ${c.retry.max_attempts} times` : "You retry them"],
    ["Sends", c.schedule.window && (c.schedule.window.from !== "00:00" || c.schedule.window.to !== "24:00") ? `${c.schedule.window.from} to ${c.schedule.window.to}` : "Any time"],
    ["Created", formatIST(c.created_at)],
  ];

  return (
    <div className="space-y-6">
      <header className="space-y-4">
        <Link to="/campaigns" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-3.5" aria-hidden /> All campaigns</Link>
        <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-4">
          <div className="min-w-0 space-y-1.5">
            <div className="flex flex-wrap items-center gap-3">
              <h1 className="truncate text-[1.375rem] font-semibold leading-tight tracking-tight">{c.name}</h1>
              <StatusBadge {...status} />
            </div>
            <p className="text-sm text-muted-foreground">
              From {c.numbers.map((x) => x.name ?? "WhatsApp").join(", ") || "WhatsApp"}
              {c.parent_id ? <> · Follow-up to <Link to="/campaigns/$id" params={{ id: c.parent_id }} className="underline underline-offset-4 hover:text-foreground">an earlier campaign</Link></> : null}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {c.status === "draft" ? <Button variant="outline" asChild><Link to="/campaigns/new" search={{ edit: id }}>Edit</Link></Button> : null}
            <DropdownMenu>
              <DropdownMenuTrigger asChild><Button variant="outline"><Copy /> Duplicate</Button></DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-64">
                {[["same", "Same people"], ["failed", "Only people it failed for"], ["not_sent", "Only people not sent to"], ["no_reply", "Only people who did not reply"]].map(([m, t]) => <DropdownMenuItem key={m} onClick={() => clone.mutate(m)}>{t}</DropdownMenuItem>)}
              </DropdownMenuContent>
            </DropdownMenu>
            {["running", "paused", "scheduled"].includes(c.status) ? <Button variant="outline" className="text-destructive hover:text-destructive" onClick={() => ask("Messages not yet sent will not be sent. Unused credits come back to you.", { title: "Stop this campaign for good?", confirmLabel: "Stop campaign" }).then((ok) => ok && act.mutate("stop"))}><Square /> Stop</Button> : null}
            {c.status === "running" ? <Button variant="outline" onClick={() => act.mutate("pause")}><Pause /> Pause</Button> : null}
            {c.status === "paused" && !c.awaiting_winner ? <Button variant="brand" onClick={() => act.mutate("resume")}><Play /> Resume</Button> : null}
            {c.status === "draft" ? <Button variant="brand" onClick={() => act.mutate("launch")}>Start sending</Button> : null}
          </div>
        </div>
        {status.hint || (c.status === "scheduled" && c.schedule.start_at) || (c.status === "running" && nextAt) || waitingRetry > 0 ? (
          <div className="space-y-2">
            {status.hint ? <p role="status" className="rounded-md bg-warning/20 px-3 py-2 text-sm">{status.hint}</p> : null}
            {c.status === "scheduled" && c.schedule.start_at ? <p role="status" className="rounded-md bg-info/15 px-3 py-2 text-sm">Scheduled for <strong className="tabular font-medium">{formatIST(c.schedule.start_at)}</strong>. Credits are kept aside until then.</p> : null}
            {c.status === "running" && nextAt ? <p role="status" className="rounded-md bg-muted px-3 py-2 text-sm">Next message at <strong className="tabular font-medium">{formatIST(nextAt)}</strong>.</p> : null}
            {waitingRetry > 0 ? <p role="status" className="rounded-md bg-muted px-3 py-2 text-sm">{waitingRetry} {waitingRetry === 1 ? "message is" : "messages are"} waiting to be tried again.</p> : null}
          </div>
        ) : null}
      </header>

      <section aria-label="Progress" className="overflow-hidden rounded-xl border bg-card">
        <div className="space-y-3 p-5">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <p className="text-sm font-medium">{total === 0 ? "No one in the list yet" : `${formatNumber(done)} of ${formatNumber(total)} finished`}</p>
            <p className="tabular text-sm text-muted-foreground">{total > 0 ? `${Math.round((n("sent") / total) * 100)}% delivered` : ""}</p>
          </div>
          <div className="flex h-2 gap-px overflow-hidden rounded-full bg-muted" role="img" aria-label={bar.map(([k, v]) => `${k} ${v}`).join(", ")}>
            {total > 0 ? bar.filter(([, v]) => v > 0).map(([k, v, cls]) => <div key={k} className={cls} style={{ width: `${(v / total) * 100}%` }} />) : null}
          </div>
        </div>
        <dl className="grid grid-cols-2 divide-x divide-y border-t md:grid-cols-5 md:divide-y-0">
          {([["Sent", n("sent"), "bg-success"], ["Failed", n("failed"), "bg-destructive"], ["Waiting", n("pending") + n("sending") + n("held"), "bg-muted-foreground/40"], ["Unsure", n("uncertain"), "bg-warning"]] as [string, number, string][]).map(([k, v, dotCls]) => (
            <div key={k} className="px-5 py-4">
              <dt className="flex items-center gap-2 text-sm text-muted-foreground"><span className={cn("size-2 rounded-full", dotCls)} aria-hidden />{k}</dt>
              <dd className="tabular mt-1.5 text-2xl font-semibold leading-none">{formatNumber(v)}</dd>
            </div>
          ))}
          <div className="col-span-2 px-5 py-4 md:col-span-1">
            <dt className="text-sm text-muted-foreground">{c.status === "draft" ? "Estimated cost" : "Cost"}</dt>
            <dd className="tabular mt-1.5 text-2xl font-semibold leading-none">{formatPaise(c.status === "draft" ? c.estimate_paise : c.spent_paise)}</dd>
          </div>
        </dl>
      </section>

      {c.awaiting_winner ? (
        <section aria-labelledby="win" className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-brand bg-accent/50 p-5">
          <div className="max-w-xl space-y-1">
            <h2 id="win" className="text-base font-semibold">The test is done. Pick the version for everyone else.</h2>
            <p className="text-sm text-muted-foreground">{n("held")} people have not been messaged yet. They will get the version you choose.{small ? " Each version reached fewer than 500 people, so the difference may be luck. Treat it as a hint." : ""}</p>
          </div>
          <div className="flex flex-wrap gap-2">{variants.map((v) => <Button key={v.key} variant="brand" disabled={winner.isPending} onClick={() => ask(`The other ${n("held")} people will each get version ${v.key}.`, { title: `Send version ${v.key} to everyone else?`, confirmLabel: `Send version ${v.key}`, danger: false }).then((ok) => ok && winner.mutate(v.key))}>Send version {v.key}</Button>)}</div>
        </section>
      ) : null}

      {needsAttention ? (
        <section aria-labelledby="fail" className="rounded-xl border bg-card">
          <div className="border-b px-5 py-3.5">
            <h2 id="fail" className="text-base font-semibold">Needs attention</h2>
            <p className="mt-0.5 text-sm text-muted-foreground">{c.retry.mode === "auto" ? "These ran out of automatic tries." : "You chose to retry failures yourself."}</p>
          </div>
          <div className="grid gap-x-8 gap-y-4 p-5 md:grid-cols-[minmax(0,1fr)_auto]">
            <div className="space-y-3">
              {([["transient", "Network or timeout problems"], ["unknown", "Errors we could not explain"], ["uncertain", "May have been sent (the service stopped while sending)"]] as const).map(([k, t]) => (
                <label key={k} className="flex items-start gap-3 text-sm">
                  <Checkbox checked={kinds.includes(k)} disabled={retryable(k) === 0} onCheckedChange={(v) => setKinds(v === true ? [...kinds, k] : kinds.filter((x) => x !== k))} className="mt-0.5" />
                  <span><span className="font-medium">{t}</span> <span className="tabular text-muted-foreground">({retryable(k)})</span>{k === "uncertain" ? <span className="block text-muted-foreground">Retrying these can send the same message twice. Only do it if you are sure.</span> : null}</span>
                </label>
              ))}
              {cannot > 0 ? <p className="text-sm text-muted-foreground"><span className="tabular">{cannot}</span> cannot be delivered (for example, not on WhatsApp). Retrying would not help.</p> : null}
            </div>
            <div className="md:self-end"><Button variant="outline" disabled={retry.isPending || kinds.every((k) => retryable(k) === 0)} onClick={() => retry.mutate()}>Retry the ones I ticked</Button></div>
          </div>
        </section>
      ) : null}

      <div className="grid items-start gap-6 xl:grid-cols-[minmax(0,1fr)_21rem]">
        <div className="min-w-0 space-y-6">
          {variants.length > 1 && d.variant_stats.length > 0 ? (
            <section aria-labelledby="ab" className="overflow-hidden rounded-xl border bg-card">
              <div className="border-b px-5 py-3.5"><h2 id="ab" className="text-base font-semibold">Which message worked</h2><p className="mt-0.5 text-sm text-muted-foreground">A reply is any message from the person after they received yours.</p></div>
              <Table containerClassName="rounded-none border-0 border-t-0">
                <TableHeader><TableRow><TableHead className="pl-5">Version</TableHead><TableHead>Message</TableHead><TableHead className="text-right">Sent</TableHead><TableHead className="text-right">Replies</TableHead><TableHead className="pr-5 text-right">Reply rate</TableHead></TableRow></TableHeader>
                <TableBody>
                  {variants.map((v) => { const st = d.variant_stats.find((x) => x.key === v.key); const rate = st && st.sent ? `${((st.replied / st.sent) * 100).toFixed(1)}%` : "—"; return (
                    <TableRow key={v.key}><TableCell className="pl-5 font-medium">{v.key}</TableCell><TableCell className="max-w-xs truncate text-muted-foreground">{v.body}</TableCell><TableCell className="tabular text-right">{st?.sent ?? 0}</TableCell><TableCell className="tabular text-right">{st?.replied ?? 0}</TableCell><TableCell className="tabular pr-5 text-right font-medium">{rate}</TableCell></TableRow>
                  ); })}
                </TableBody>
              </Table>
            </section>
          ) : null}

          <section aria-labelledby="rec-title" className="overflow-hidden rounded-xl border bg-card">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-3.5">
              <h2 id="rec-title" className="text-base font-semibold">Who it went to</h2>
              <div role="tablist" aria-label="Filter people" className="flex flex-wrap gap-1 rounded-md bg-muted p-0.5 text-sm">
                {tabs.map(([f, label, count]) => (
                  <button key={f} role="tab" aria-selected={filter === f} onClick={() => setFilter(f)} className={cn("flex items-center gap-1.5 rounded px-2.5 py-1 transition-colors", filter === f ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>
                    {label}<span className="tabular text-xs text-muted-foreground">{formatNumber(count)}</span>
                  </button>
                ))}
              </div>
            </div>
            {rows.length === 0 ? (
              <p className="px-6 py-12 text-center text-sm text-muted-foreground">{d.recipients.length === 0 ? "No one yet. The list is made when you start the campaign." : "No one in this view."}</p>
            ) : (
              <Table containerClassName="rounded-none border-0 border-t-0">
                <TableHeader><TableRow><TableHead className="pl-5">Person</TableHead><TableHead>Result</TableHead>{variants.length > 1 ? <TableHead>Version</TableHead> : null}<TableHead>Message sent</TableHead><TableHead>Via</TableHead><TableHead>Note</TableHead><TableHead className="pr-5 text-right">Updated</TableHead></TableRow></TableHeader>
                <TableBody>
                  {rows.map((r) => (
                    <TableRow key={r.contact_id}>
                      <TableCell className="pl-5">
                        <p className="font-medium leading-tight">{r.name ?? <span className="text-muted-foreground">No name</span>}</p>
                        <p className="tabular mt-0.5 text-xs text-muted-foreground">{r.phone}</p>
                      </TableCell>
                      <TableCell><StatusBadge {...(recipientTone[r.status] ?? { tone: "neutral" as Tone, label: r.status })} /></TableCell>
                      {variants.length > 1 ? <TableCell>{r.variant ?? "—"}</TableCell> : null}
                      <TableCell className="max-w-64">
                        {r.sent_text ? <span className="line-clamp-2 text-sm" title={r.sent_text}>{r.sent_text}</span> : <span className="text-muted-foreground">—</span>}
                        {r.sent_text && !r.name ? <p className="mt-0.5 text-xs text-muted-foreground">No saved name, used “{c.name_fallback || "there"}”</p> : null}
                      </TableCell>
                      <TableCell className="text-muted-foreground">{r.via ?? "—"}</TableCell>
                      <TableCell className="max-w-56 text-muted-foreground"><span className="line-clamp-2 text-sm">{r.error ? `${r.error}${r.error_kind ? ` · ${kindLabel[r.error_kind] ?? r.error_kind}` : ""}` : r.next_attempt_at ? `Trying again ${formatIST(r.next_attempt_at)}` : r.attempts > 1 ? `${r.attempts} tries` : "—"}</span></TableCell>
                      <TableCell className="tabular whitespace-nowrap pr-5 text-right text-muted-foreground">{formatIST(r.at)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
            {d.recipients.length >= 300 ? <p className="border-t px-5 py-3 text-xs text-muted-foreground">Showing the first 300 people.</p> : null}
          </section>
        </div>

        <aside aria-label="Message and settings" className="min-w-0 space-y-6 xl:sticky xl:top-20">
          <section aria-labelledby="msg-title" className="overflow-hidden rounded-xl border bg-card">
            <div className="border-b px-5 py-3.5"><h2 id="msg-title" className="text-base font-semibold">Message</h2>{c.status === "draft" ? <p className="mt-0.5 text-sm text-muted-foreground">You can still change this.</p> : null}</div>
            <div className="space-y-4 p-5">
              {(variants.length > 1 ? variants : [{ key: "", body: c.body }]).map((v) => (
                <div key={v.key}>{v.key ? <p className="mb-1.5 text-xs font-medium text-muted-foreground">Version {v.key}</p> : null}<p className="whitespace-pre-wrap break-words rounded-lg bg-muted/60 p-3.5 text-sm leading-relaxed">{v.body}</p></div>
              ))}
            </div>
          </section>
          <section aria-labelledby="set-title" className="overflow-hidden rounded-xl border bg-card">
            <div className="border-b px-5 py-3.5"><h2 id="set-title" className="text-base font-semibold">Settings</h2>{c.status !== "draft" ? <p className="mt-0.5 text-sm text-muted-foreground">A started campaign cannot be changed.</p> : null}</div>
            <dl className="divide-y text-sm">
              {settings.map(([k, v]) => <div key={k} className="flex justify-between gap-6 px-5 py-3"><dt className="shrink-0 text-muted-foreground">{k}</dt><dd className="min-w-0 break-words text-right">{v}</dd></div>)}
            </dl>
          </section>
        </aside>
      </div>
    </div>
  );
}
