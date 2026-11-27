import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Megaphone, Plus } from "lucide-react";
import { toast } from "sonner";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type CampaignRow } from "@/lib/api";
import { formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/campaigns/")({ component: CampaignsPage });

function CampaignsPage() {
  const qc = useQueryClient();
  const list = useQuery({
    queryKey: ["campaigns"],
    queryFn: () => api<{ campaigns: CampaignRow[] }>(orgPath("/campaigns")),
    refetchInterval: 5000,
  });
  const act = useMutation({
    mutationFn: ({ id, what }: { id: string; what: "launch" | "stop" | "pause" | "resume" }) => api(orgPath(`/campaigns/${id}/${what}`), { method: "POST" }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["campaigns"] }),
    onError: (e) => toast.error((e as Error).message),
  });
  const rows = list.data?.campaigns ?? [];

  return (
    <>
      <PageHeader
        title="Campaigns"
        description="Send a WhatsApp message to a group of contacts, slowly and safely."
        actions={<Button asChild variant="brand"><Link to="/campaigns/new"><Plus /> New campaign</Link></Button>}
      />
      {list.isError ? (
        <p role="alert" className="text-sm text-destructive">{(list.error as Error).message}</p>
      ) : rows.length === 0 && !list.isLoading ? (
        <EmptyState icon={Megaphone} title="No campaigns yet" description="Pick who to message, write it once, and we send it slowly so your number stays safe." action={<Button asChild variant="brand"><Link to="/campaigns/new">Create your first campaign</Link></Button>} />
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Campaign</TableHead>
              <TableHead>Status</TableHead>
              <TableHead className="w-56">Progress</TableHead>
              <TableHead className="text-right">Sent</TableHead>
              <TableHead className="text-right">Failed</TableHead>
              <TableHead className="text-right">Cost</TableHead>
              <TableHead><span className="sr-only">Actions</span></TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((c) => {
              const total = c.sent + c.failed + c.pending;
              return (
                <TableRow key={c.id}>
                  <TableCell className="font-medium">{c.name}</TableCell>
                  <TableCell><StatusBadge {...statusTone(c.status)} /></TableCell>
                  <TableCell>
                    {total > 0 ? (
                      <div className="flex items-center gap-3">
                        <div className="flex h-1.5 w-32 overflow-hidden rounded-full bg-muted" role="img" aria-label={`${c.sent} sent, ${c.failed} failed, ${c.pending} waiting`}>
                          <span className="bg-brand" style={{ width: `${(c.sent / total) * 100}%` }} />
                          <span className="bg-destructive" style={{ width: `${(c.failed / total) * 100}%` }} />
                        </div>
                        <span className="tabular text-xs text-muted-foreground">{Math.round(((c.sent + c.failed) / total) * 100)}%</span>
                      </div>
                    ) : <span className="text-muted-foreground">—</span>}
                  </TableCell>
                  <TableCell className="tabular text-right">{c.sent}</TableCell>
                  <TableCell className="tabular text-right">{c.failed}</TableCell>
                  <TableCell className="tabular text-right">{formatPaise(c.status === "draft" ? c.estimate_paise : c.spent_paise)}{c.status === "draft" ? <span className="text-muted-foreground"> est.</span> : null}</TableCell>
                  <TableCell className="text-right">
                    <span className="inline-flex gap-1">
                      {c.status === "draft" ? <Button size="sm" variant="brand" onClick={() => act.mutate({ id: c.id, what: "launch" })}>Start</Button> : null}
                      {c.status === "running" ? <Button size="sm" variant="outline" onClick={() => act.mutate({ id: c.id, what: "pause" })}>Pause</Button> : null}
                      {c.status === "paused" ? <Button size="sm" variant="brand" onClick={() => act.mutate({ id: c.id, what: "resume" })}>Resume</Button> : null}
                      {c.status === "running" || c.status === "paused" ? <Button size="sm" variant="ghost" onClick={() => confirm("Stop this campaign for good? Messages not yet sent will not be sent.") && act.mutate({ id: c.id, what: "stop" })}>Stop</Button> : null}
                    </span>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
    </>
  );
}

function statusTone(status: string): { tone: Tone; label: string } {
  switch (status) {
    case "running": return { tone: "success", label: "Sending" };
    case "completed": return { tone: "neutral", label: "Finished" };
    case "paused": return { tone: "warning", label: "Paused" };
    case "stopped": return { tone: "warning", label: "Stopped" };
    case "failed": return { tone: "danger", label: "Failed" };
    default: return { tone: "info", label: "Draft" };
  }
}
