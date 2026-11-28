import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Pause, Play, Square, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import { useConfirm } from "@/components/app/confirm";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type VoiceCampaignDetail } from "@/lib/api";
import { formatDuration, formatIST, formatNumber, formatPaise } from "@/lib/format";
import { callTone, campaignTone } from "@/lib/calls";

export const Route = createFileRoute("/_app/calls/$id")({ component: CallCampaign });

function CallCampaign() {
  const { id } = Route.useParams();
  const ask = useConfirm();
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["voice-campaign", id], queryFn: () => api<VoiceCampaignDetail>(orgPath(`/voice/campaigns/${id}`)), refetchInterval: 4000 });
  const act = useMutation({
    mutationFn: (what: "pause" | "resume" | "stop") => api(orgPath(`/voice/campaigns/${id}/${what}`), { method: "POST" }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["voice-campaign", id] }),
    onError: (e) => toast.error((e as Error).message),
  });
  if (q.isError) return <p role="alert" className="text-sm text-destructive">{(q.error as Error).message}</p>;
  if (!q.data) return null;
  const { campaign: c, counts, calls } = q.data;
  const n = (k: string) => counts[k] ?? 0;
  const total = Object.values(counts).reduce((a, b) => a + b, 0);
  const done = total - n("queued") - n("ringing") - n("in_progress");
  const t = campaignTone[c.status] ?? { tone: "neutral" as Tone, label: c.status };
  const stats: [string, number][] = [["People", total], ["Answered", n("completed")], ["No answer", n("busy") + n("no_answer")], ["Failed", n("failed") + n("canceled")], ["Still to call", n("queued") + n("ringing") + n("in_progress")]];
  return (
    <div className="space-y-6">
      <div>
        <Link to="/calls" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-4" /> Calls</Link>
        <div className="mt-2 flex flex-wrap items-center justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3"><h1 className="truncate text-[1.375rem] font-semibold leading-tight tracking-tight">{c.name}</h1><StatusBadge {...t} /></div>
          <div className="flex gap-2">
            {c.status === "running" ? <Button variant="outline" onClick={() => act.mutate("pause")}><Pause /> Pause</Button> : null}
            {c.status === "paused" ? <Button variant="brand" onClick={() => act.mutate("resume")}><Play /> Resume</Button> : null}
            {c.status === "running" || c.status === "paused" ? <Button variant="outline" onClick={() => ask("Calls not yet made are cancelled and unused credits go back. Calls already ringing finish.", { title: "Stop this campaign?", confirmLabel: "Stop" }).then((ok) => ok && act.mutate("stop"))}><Square /> Stop</Button> : null}
          </div>
        </div>
      </div>
      {c.note ? <p role="status" className="flex items-start gap-2 rounded-lg border border-warning/40 bg-warning/10 px-4 py-3 text-sm"><TriangleAlert className="mt-0.5 size-4 shrink-0" />{c.note}</p> : null}
      <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border bg-border sm:grid-cols-5">
        {stats.map(([label, v]) => <div key={label} className="bg-card px-4 py-3"><p className="text-xs text-muted-foreground">{label}</p><p className="tabular mt-1 text-xl font-semibold">{formatNumber(v)}</p></div>)}
      </div>
      <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_20rem]">
        <section className="overflow-hidden rounded-xl border bg-card">
          <div className="border-b px-5 py-3.5"><h2 className="text-base font-semibold">Who was called <span className="font-normal text-muted-foreground">· {done} of {total} done</span></h2></div>
          <Table containerClassName="rounded-none border-0">
            <TableHeader><TableRow><TableHead className="pl-5">Person</TableHead><TableHead>Result</TableHead><TableHead className="text-right">Length</TableHead><TableHead className="text-right">Cost</TableHead><TableHead className="pr-5 text-right">When</TableHead></TableRow></TableHeader>
            <TableBody>
              {calls.map((k) => {
                const s = callTone[k.status] ?? { tone: "neutral" as Tone, label: k.status };
                return (
                  <TableRow key={k.id}>
                    <TableCell className="pl-5"><p className="font-medium leading-tight">{k.name ?? <span className="text-muted-foreground">No name</span>}</p><p className="tabular mt-0.5 text-xs text-muted-foreground">{k.to}</p></TableCell>
                    <TableCell><StatusBadge {...s} hint={k.error ?? undefined} />{k.error && k.status !== "completed" ? <p className="mt-0.5 max-w-52 truncate text-xs text-muted-foreground" title={k.error}>{k.error.replace(/_/g, " ")}</p> : null}</TableCell>
                    <TableCell className="tabular text-right">{k.duration_sec ? formatDuration(k.duration_sec) : "—"}</TableCell>
                    <TableCell className="tabular text-right">{k.cost_paise ? formatPaise(k.cost_paise) : "—"}</TableCell>
                    <TableCell className="tabular whitespace-nowrap pr-5 text-right text-muted-foreground">{formatIST(k.at)}</TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </section>
        <aside className="min-w-0 space-y-6 xl:sticky xl:top-20 xl:self-start">
          <section className="rounded-xl border bg-card p-5">
            <h2 className="text-base font-semibold">What the call says</h2>
            {c.source === "audio" ? <p className="mt-3 text-sm">Plays your recording <span className="font-medium">{c.clip_name ?? ""}</span>, then ends.</p> : <p className="mt-3 whitespace-pre-wrap rounded-lg bg-muted p-3 text-sm leading-relaxed">{c.text}</p>}
            <dl className="mt-4 space-y-2 text-sm">
              {c.source === "text" ? <div className="flex justify-between gap-3"><dt className="text-muted-foreground">Language</dt><dd>{c.language === "hi-IN" ? "Hindi" : "English"}</dd></div> : null}
              <div className="flex justify-between gap-3"><dt className="text-muted-foreground">Calling hours</dt><dd className="tabular">{c.window ? `${c.window.from} to ${c.window.to}` : "—"}</dd></div>
              <div className="flex justify-between gap-3"><dt className="text-muted-foreground">Who</dt><dd>{c.tag ?? "Everyone"}</dd></div>
              <div className="flex justify-between gap-3"><dt className="text-muted-foreground">Billing</dt><dd>{c.billing === "own_key" ? "Your Edesy account" : "Your credits"}</dd></div>
              {c.billing !== "own_key" ? <div className="flex justify-between gap-3"><dt className="text-muted-foreground">Spent</dt><dd className="tabular">{formatPaise(c.spent_paise)}</dd></div> : null}
            </dl>
          </section>
        </aside>
      </div>
    </div>
  );
}
