import { useConfirm } from "@/components/app/confirm";
import { useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Copy } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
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

  return (
    <div className="space-y-8">
      <div>
        <Link to="/campaigns" className="mb-3 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-3.5" aria-hidden /> All campaigns</Link>
        <PageHeader
          title={c.name}
          description={`From ${c.numbers.map((x) => x.name ?? "WhatsApp").join(", ") || "WhatsApp"} · created ${formatIST(c.created_at)}`}
          actions={
            <>
              <StatusBadge {...status} />
              {c.status === "draft" ? <Button variant="outline" asChild><Link to="/campaigns/new" search={{ edit: id }}>Edit</Link></Button> : null}
              <DropdownMenu>
                <DropdownMenuTrigger asChild><Button variant="outline"><Copy /> Duplicate</Button></DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-64">
                  {[["same", "Same people"], ["failed", "Only people it failed for"], ["not_sent", "Only people not sent to"], ["no_reply", "Only people who did not reply"]].map(([m, t]) => <DropdownMenuItem key={m} onClick={() => clone.mutate(m)}>{t}</DropdownMenuItem>)}
                </DropdownMenuContent>
              </DropdownMenu>
              {c.status === "draft" ? <Button variant="brand" onClick={() => act.mutate("launch")}>Start sending</Button> : null}
              {c.status === "running" ? <Button variant="outline" onClick={() => act.mutate("pause")}>Pause</Button> : null}
              {c.status === "paused" && !c.awaiting_winner ? <Button variant="brand" onClick={() => act.mutate("resume")}>Resume</Button> : null}
              {["running", "paused", "scheduled"].includes(c.status) ? <Button variant="ghost" onClick={() => ask("Messages not yet sent will not be sent. Unused credits come back to you.", { title: "Stop this campaign for good?", confirmLabel: "Stop campaign" }).then((ok) => ok && act.mutate("stop"))}>Stop</Button> : null}
            </>
          }
        />
        <div className="space-y-2">
          {c.parent_id ? <p className="text-sm text-muted-foreground">Follow-up to <Link to="/campaigns/$id" params={{ id: c.parent_id }} className="underline underline-offset-4">an earlier campaign</Link>.</p> : null}
          {status.hint ? <p role="status" className="rounded-md bg-warning/20 px-3 py-2 text-sm">{status.hint}</p> : null}
          {c.status === "scheduled" && c.schedule.start_at ? <p role="status" className="rounded-md bg-info/15 px-3 py-2 text-sm">Scheduled for <strong className="tabular font-medium">{formatIST(c.schedule.start_at)}</strong>. Credits are kept aside until then.</p> : null}
          {c.status === "running" && nextAt ? <p role="status" className="rounded-md bg-muted px-3 py-2 text-sm">Next message at <strong className="tabular font-medium">{formatIST(nextAt)}</strong>.</p> : null}
          {waitingRetry > 0 ? <p role="status" className="rounded-md bg-muted px-3 py-2 text-sm">{waitingRetry} {waitingRetry === 1 ? "message is" : "messages are"} waiting to be tried again.</p> : null}
        </div>
      </div>

      <dl className="grid grid-cols-2 divide-x divide-y overflow-hidden rounded-lg border bg-card md:grid-cols-6 md:divide-y-0">
        {([["Sent", n("sent")], ["Failed", n("failed")], ["Waiting", n("pending") + n("sending")], ["May have been sent", n("uncertain")], ["Skipped", n("skipped")]] as [string, number][]).map(([k, v]) => (
          <div key={k} className="px-5 py-4"><dt className="text-sm text-muted-foreground">{k}</dt><dd className="tabular mt-1 text-xl font-semibold">{formatNumber(v)}</dd></div>
        ))}
        <div className="px-5 py-4"><dt className="text-sm text-muted-foreground">{c.status === "draft" ? "Estimated cost" : "Cost"}</dt><dd className="tabular mt-1 text-xl font-semibold">{formatPaise(c.status === "draft" ? c.estimate_paise : c.spent_paise)}</dd></div>
      </dl>

      {c.awaiting_winner ? (
        <section aria-labelledby="win" className="space-y-3 rounded-lg border border-brand bg-accent/50 p-5">
          <h2 id="win" className="text-base font-semibold">The test is done. Pick the version for everyone else.</h2>
          <p className="text-sm text-muted-foreground">{n("held")} people have not been messaged yet. They will get the version you choose.{small ? " Each version reached fewer than 500 people, so the difference may be luck. Treat it as a hint." : ""}</p>
          <div className="flex flex-wrap gap-2">{variants.map((v) => <Button key={v.key} variant="brand" disabled={winner.isPending} onClick={() => ask(`The other ${n("held")} people will each get version ${v.key}.`, { title: `Send version ${v.key} to everyone else?`, confirmLabel: `Send version ${v.key}`, danger: false }).then((ok) => ok && winner.mutate(v.key))}>Send version {v.key}</Button>)}</div>
        </section>
      ) : null}

      {d.recipients.some((r) => ["failed", "uncertain"].includes(r.status)) ? (
        <section aria-labelledby="fail" className="grid gap-6 rounded-lg border p-5 md:grid-cols-[15rem_minmax(0,1fr)] md:gap-10">
          <div><h2 id="fail" className="text-base font-semibold">Needs attention</h2><p className="mt-2 text-sm text-muted-foreground">{c.retry.mode === "auto" ? "These ran out of automatic tries." : "You chose to retry failures yourself."}</p></div>
          <div className="space-y-4">
            {([["transient", "Network or timeout problems"], ["unknown", "Errors we could not explain"], ["uncertain", "May have been sent (the service stopped while sending)"]] as const).map(([k, t]) => (
              <label key={k} className="flex items-start gap-3 text-sm">
                <Checkbox checked={kinds.includes(k)} disabled={retryable(k) === 0} onCheckedChange={(v) => setKinds(v === true ? [...kinds, k] : kinds.filter((x) => x !== k))} className="mt-0.5" />
                <span><span className="font-medium">{t}</span> <span className="tabular text-muted-foreground">({retryable(k)})</span>{k === "uncertain" ? <span className="block text-muted-foreground">Retrying these can send the same message twice. Only do it if you are sure.</span> : null}</span>
              </label>
            ))}
            {cannot > 0 ? <p className="text-sm text-muted-foreground"><span className="tabular">{cannot}</span> cannot be delivered (for example, not on WhatsApp). Retrying would not help.</p> : null}
            <Button variant="outline" disabled={retry.isPending || kinds.every((k) => retryable(k) === 0)} onClick={() => retry.mutate()}>Retry the ones I ticked</Button>
          </div>
        </section>
      ) : null}

      {variants.length > 1 && d.variant_stats.length > 0 ? (
        <section aria-labelledby="ab" className="space-y-3">
          <h2 id="ab" className="text-base font-semibold">Which message worked</h2>
          <Table>
            <TableHeader><TableRow><TableHead>Version</TableHead><TableHead>Message</TableHead><TableHead className="text-right">Sent</TableHead><TableHead className="text-right">Replies</TableHead><TableHead className="text-right">Reply rate</TableHead></TableRow></TableHeader>
            <TableBody>
              {variants.map((v) => { const s = d.variant_stats.find((x) => x.key === v.key); const rate = s && s.sent ? `${((s.replied / s.sent) * 100).toFixed(1)}%` : "—"; return (
                <TableRow key={v.key}><TableCell className="font-medium">{v.key}</TableCell><TableCell className="max-w-md truncate text-muted-foreground">{v.body}</TableCell><TableCell className="tabular text-right">{s?.sent ?? 0}</TableCell><TableCell className="tabular text-right">{s?.replied ?? 0}</TableCell><TableCell className="tabular text-right font-medium">{rate}</TableCell></TableRow>
              ); })}
            </TableBody>
          </Table>
          <p className="text-sm text-muted-foreground">A reply is any message from the person after they received yours.</p>
        </section>
      ) : null}

      <section aria-labelledby="msg-title" className="grid gap-6 md:grid-cols-[15rem_minmax(0,1fr)] md:gap-10">
        <div><h2 id="msg-title" className="text-base font-semibold">Message and settings</h2><p className="mt-2 text-sm text-muted-foreground">{c.status === "draft" ? "You can still change these." : "A started campaign cannot be changed."}</p></div>
        <div className="space-y-4">
          {(variants.length > 1 ? variants : [{ key: "", body: c.body }]).map((v) => (
            <div key={v.key}>{v.key ? <p className="mb-1 text-xs font-medium text-muted-foreground">Version {v.key}</p> : null}<p className="whitespace-pre-wrap break-words rounded-lg border bg-card p-4 text-sm">{v.body}</p></div>
          ))}
          <dl className="divide-y rounded-lg border text-sm">
            {[
              ["Sending to", c.specific_audience !== null ? `${c.specific_audience} chosen people` : c.tag ? `People tagged ${c.tag}` : "Everyone"],
              ["Numbers", c.numbers.map((x) => `${x.name ?? "WhatsApp"}${x.status !== "connected" ? " (not connected)" : ""}`).join(", ")],
              ["Speed", `${presetInfo[pacing.preset]?.title ?? "Custom"}${c.risk !== "safe" ? " (faster than Safe)" : ""}`],
              ["If a message fails", c.retry.mode === "auto" ? `Retried up to ${c.retry.max_attempts} times` : "You retry them"],
              ["Sends", c.schedule.window && (c.schedule.window.from !== "00:00" || c.schedule.window.to !== "24:00") ? `${c.schedule.window.from} to ${c.schedule.window.to}` : "Any time"],
            ].map(([k, v]) => <div key={k} className="flex justify-between gap-6 px-4 py-2.5"><dt className="text-muted-foreground">{k}</dt><dd className="text-right">{v}</dd></div>)}
          </dl>
        </div>
      </section>

      <section aria-labelledby="rec-title">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
          <h2 id="rec-title" className="text-base font-semibold">Who it went to</h2>
          <div role="tablist" aria-label="Filter people" className="flex gap-1 rounded-md bg-muted p-0.5 text-sm">
            {["all", "sent", "failed", "pending", "uncertain", "skipped"].map((f) => (
              <button key={f} role="tab" aria-selected={filter === f} onClick={() => setFilter(f)} className={cn("rounded px-3 py-1 transition-colors", filter === f ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>
                {f === "all" ? "All" : f === "pending" ? "Waiting" : recipientTone[f]?.label ?? f}
              </button>
            ))}
          </div>
        </div>
        {rows.length === 0 ? (
          <p className="rounded-lg border border-dashed px-6 py-10 text-center text-sm text-muted-foreground">{d.recipients.length === 0 ? "No one yet. The list is made when you start the campaign." : "No one in this view."}</p>
        ) : (
          <Table>
            <TableHeader><TableRow><TableHead>Person</TableHead><TableHead>Phone</TableHead><TableHead>Result</TableHead>{variants.length > 1 ? <TableHead>Version</TableHead> : null}<TableHead>Via</TableHead><TableHead className="text-right">Tries</TableHead><TableHead>Note</TableHead><TableHead className="text-right">Updated</TableHead></TableRow></TableHeader>
            <TableBody>
              {rows.map((r) => (
                <TableRow key={r.contact_id}>
                  <TableCell className="font-medium">{r.name ?? <span className="text-muted-foreground">No name</span>}</TableCell>
                  <TableCell className="tabular text-muted-foreground">{r.phone}</TableCell>
                  <TableCell><StatusBadge {...(recipientTone[r.status] ?? { tone: "neutral" as Tone, label: r.status })} /></TableCell>
                  {variants.length > 1 ? <TableCell>{r.variant ?? "—"}</TableCell> : null}
                  <TableCell className="text-muted-foreground">{r.via ?? "—"}</TableCell>
                  <TableCell className="tabular text-right">{r.attempts || "—"}</TableCell>
                  <TableCell className="text-muted-foreground">{r.error ? `${r.error}${r.error_kind ? ` · ${kindLabel[r.error_kind] ?? r.error_kind}` : ""}` : r.next_attempt_at ? `Trying again ${formatIST(r.next_attempt_at)}` : "—"}</TableCell>
                  <TableCell className="tabular text-right text-muted-foreground">{formatIST(r.at)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
        {d.recipients.length >= 300 ? <p className="mt-2 text-xs text-muted-foreground">Showing the first 300 people.</p> : null}
      </section>
    </div>
  );
}
