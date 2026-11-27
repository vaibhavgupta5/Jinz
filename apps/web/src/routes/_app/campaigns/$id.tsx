import { useState } from "react";
import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, type CampaignDetail } from "@/lib/api";
import { campaignStatus } from "@/lib/campaign";
import { formatIST, formatNumber, formatPaise } from "@/lib/format";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/campaigns/$id")({ component: CampaignPage });

const recipientTone: Record<string, { tone: Tone; label: string }> = {
  sent: { tone: "success", label: "Sent" },
  failed: { tone: "danger", label: "Failed" },
  pending: { tone: "info", label: "Waiting" },
  skipped: { tone: "neutral", label: "Skipped" },
};

function CampaignPage() {
  const { id } = Route.useParams();
  const qc = useQueryClient();
  const [filter, setFilter] = useState<string>("all");
  const [editing, setEditing] = useState(false);
  const detail = useQuery({
    queryKey: ["campaign", id],
    queryFn: () => api<CampaignDetail>(orgPath(`/campaigns/${id}`)),
    refetchInterval: 4000,
  });
  const refresh = () => { qc.invalidateQueries({ queryKey: ["campaign", id] }); qc.invalidateQueries({ queryKey: ["campaigns"] }); qc.invalidateQueries({ queryKey: ["credits"] }); };
  const act = useMutation({
    mutationFn: (what: "launch" | "stop" | "pause" | "resume") => api(orgPath(`/campaigns/${id}/${what}`), { method: "POST" }),
    onSuccess: refresh,
    onError: (e) => toast.error((e as Error).message),
  });

  if (detail.isError) return <p role="alert" className="text-sm text-destructive">{(detail.error as Error).message}</p>;
  const d = detail.data;
  if (!d) return <p className="text-sm text-muted-foreground">Loading…</p>;
  const c = d.campaign;
  const count = (s: string) => d.recipients.filter((r) => r.status === s).length;
  const counts = { sent: count("sent"), failed: count("failed"), pending: count("pending"), skipped: count("skipped") };
  const status = campaignStatus({ status: c.status, pending: counts.pending, account_status: c.account_status });
  const rows = d.recipients.filter((r) => filter === "all" || r.status === filter);

  return (
    <div className="space-y-8">
      <div>
        <Link to="/campaigns" className="mb-3 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-3.5" aria-hidden /> All campaigns</Link>
        <PageHeader
          title={c.name}
          description={`Sent from ${c.account_name ?? "WhatsApp"} · created ${formatIST(c.created_at)}`}
          actions={
            <>
              <StatusBadge {...status} />
              {c.status === "draft" ? <Button variant="brand" onClick={() => act.mutate("launch")}>Start sending</Button> : null}
              {c.status === "running" ? <Button variant="outline" onClick={() => act.mutate("pause")}>Pause</Button> : null}
              {c.status === "paused" ? <Button variant="brand" onClick={() => act.mutate("resume")}>Resume</Button> : null}
              {c.status === "running" || c.status === "paused" ? <Button variant="ghost" onClick={() => confirm("Stop this campaign for good? Messages not yet sent will not be sent.") && act.mutate("stop")}>Stop</Button> : null}
            </>
          }
        />
        {status.hint ? <p role="status" className="rounded-md bg-warning/20 px-3 py-2 text-sm">{status.hint}</p> : null}
      </div>

      <dl className="grid grid-cols-2 divide-x divide-y overflow-hidden rounded-lg border bg-card md:grid-cols-5 md:divide-y-0">
        {[["Sent", formatNumber(counts.sent)], ["Failed", formatNumber(counts.failed)], ["Waiting", formatNumber(counts.pending)], ["Skipped", formatNumber(counts.skipped)], [c.status === "draft" ? "Estimated cost" : "Cost", formatPaise(c.status === "draft" ? c.estimate_paise : c.spent_paise)]].map(([k, v]) => (
          <div key={k} className="px-5 py-4"><dt className="text-sm text-muted-foreground">{k}</dt><dd className="tabular mt-1 text-xl font-semibold">{v}</dd></div>
        ))}
      </dl>

      <section aria-labelledby="msg-title" className="grid gap-6 md:grid-cols-[15rem_minmax(0,1fr)] md:gap-10">
        <div>
          <h2 id="msg-title" className="text-base font-semibold">Message</h2>
          <p className="mt-2 text-sm text-muted-foreground">{c.status === "draft" ? "You can still change this. Once the campaign starts it is locked." : "This is what went out. A started campaign cannot be changed."}</p>
        </div>
        {editing && c.status === "draft" ? (
          <EditForm id={id} initial={c} onDone={() => { setEditing(false); refresh(); }} onCancel={() => setEditing(false)} />
        ) : (
          <div className="space-y-4">
            <p className="whitespace-pre-wrap break-words rounded-lg border bg-card p-4 text-sm">{c.body}</p>
            <p className="text-sm text-muted-foreground">Sending to {c.tag ? <>people tagged <strong className="font-medium text-foreground">{c.tag}</strong></> : "everyone"}.</p>
            {c.status === "draft" ? <Button variant="outline" size="sm" onClick={() => setEditing(true)}>Edit campaign</Button> : null}
          </div>
        )}
      </section>

      <section aria-labelledby="rec-title">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
          <h2 id="rec-title" className="text-base font-semibold">Who it went to</h2>
          <div role="tablist" aria-label="Filter people" className="flex gap-1 rounded-md bg-muted p-0.5 text-sm">
            {["all", "sent", "failed", "pending", "skipped"].map((f) => (
              <button key={f} role="tab" aria-selected={filter === f} onClick={() => setFilter(f)} className={cn("rounded px-3 py-1 capitalize transition-colors", filter === f ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>
                {f === "all" ? "All" : f === "pending" ? "Waiting" : f}
              </button>
            ))}
          </div>
        </div>
        {rows.length === 0 ? (
          <p className="rounded-lg border border-dashed px-6 py-10 text-center text-sm text-muted-foreground">{d.recipients.length === 0 ? "No one yet. The list is made when you start the campaign." : "No one in this view."}</p>
        ) : (
          <Table>
            <TableHeader><TableRow><TableHead>Person</TableHead><TableHead>Phone</TableHead><TableHead>Result</TableHead><TableHead>Note</TableHead><TableHead className="text-right">Updated</TableHead></TableRow></TableHeader>
            <TableBody>
              {rows.map((r) => (
                <TableRow key={r.contact_id}>
                  <TableCell className="font-medium">{r.name ?? <span className="text-muted-foreground">No name</span>}</TableCell>
                  <TableCell className="tabular text-muted-foreground">{r.phone}</TableCell>
                  <TableCell><StatusBadge {...(recipientTone[r.status] ?? { tone: "neutral" as Tone, label: r.status })} /></TableCell>
                  <TableCell className="text-muted-foreground">{r.error ?? "—"}</TableCell>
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

function EditForm({ id, initial, onDone, onCancel }: { id: string; initial: CampaignDetail["campaign"]; onDone: () => void; onCancel: () => void }) {
  const [name, setName] = useState(initial.name);
  const [body, setBody] = useState(initial.body);
  const [tag, setTag] = useState(initial.tag ?? "");
  const save = useMutation({
    mutationFn: () => api(orgPath(`/campaigns/${id}`), { method: "PUT", body: { name, body, tag: tag || null } }),
    onSuccess: () => { toast.success("Saved"); onDone(); },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <form className="space-y-5" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
      <div className="space-y-2"><Label htmlFor="en">Campaign name</Label><Input id="en" value={name} onChange={(e) => setName(e.target.value)} /></div>
      <div className="space-y-2"><Label htmlFor="eb">Message</Label><Textarea id="eb" rows={6} value={body} onChange={(e) => setBody(e.target.value)} /></div>
      <div className="space-y-2"><Label htmlFor="et">Only people with this tag (optional)</Label><Input id="et" value={tag} onChange={(e) => setTag(e.target.value)} placeholder="Leave empty for everyone" /></div>
      <div className="flex gap-2"><Button type="submit" variant="brand" disabled={save.isPending || !name.trim() || !body.trim()}>Save changes</Button><Button type="button" variant="ghost" onClick={onCancel}>Cancel</Button></div>
    </form>
  );
}
