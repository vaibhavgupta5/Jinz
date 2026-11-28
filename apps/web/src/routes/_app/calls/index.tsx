import { useState } from "react";
import { Link, createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { Phone, Plus } from "lucide-react";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type CallRow, type VoiceCampaignRow } from "@/lib/api";
import { formatDuration, formatIST, formatNumber, formatPaise } from "@/lib/format";
import { callTone, campaignTone } from "@/lib/calls";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/calls/")({ component: CallsPage });

function CallsPage() {
  const [tab, setTab] = useState<"campaigns" | "calls">("campaigns");
  const camps = useQuery({ queryKey: ["voice-campaigns"], queryFn: () => api<{ campaigns: VoiceCampaignRow[] }>(orgPath("/voice/campaigns")), refetchInterval: 5000 });
  const calls = useQuery({ queryKey: ["calls"], queryFn: () => api<{ calls: CallRow[] }>(orgPath("/calls")), refetchInterval: 10000, enabled: tab === "calls" });
  const rows = camps.data?.campaigns ?? [];
  const log = calls.data?.calls ?? [];
  return (
    <>
      <PageHeader
        title="Calls"
        description="Call your contacts with a spoken message or your own recording. The call plays the message, then ends."
        actions={<Button asChild variant="brand"><Link to="/calls/new"><Plus /> New call campaign</Link></Button>}
      />
      <div role="tablist" aria-label="Calls view" className="mb-4 inline-flex gap-1 rounded-md bg-muted p-0.5 text-sm">
        {([["campaigns", "Campaigns"], ["calls", "Every call"]] as const).map(([k, label]) => (
          <button key={k} role="tab" aria-selected={tab === k} onClick={() => setTab(k)} className={cn("rounded px-3 py-1 transition-colors", tab === k ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>{label}</button>
        ))}
      </div>
      {tab === "campaigns" ? (
        rows.length === 0 && !camps.isLoading ? (
          <EmptyState icon={Phone} title="No call campaigns yet" description="Pick your contacts, write what the call says or upload a recording, and we call them one by one inside the hours you choose." action={<Button asChild variant="brand"><Link to="/calls/new">Create your first call campaign</Link></Button>} />
        ) : (
          <Table>
            <TableHeader><TableRow><TableHead>Campaign</TableHead><TableHead>Status</TableHead><TableHead className="text-right">People</TableHead><TableHead className="text-right">Answered</TableHead><TableHead className="text-right">No answer</TableHead><TableHead className="text-right">Failed</TableHead><TableHead className="text-right">Cost</TableHead></TableRow></TableHeader>
            <TableBody>
              {rows.map((c) => {
                const t = campaignTone[c.status] ?? { tone: "neutral" as Tone, label: c.status };
                return (
                  <TableRow key={c.id}>
                    <TableCell><Link to="/calls/$id" params={{ id: c.id }} className="font-medium hover:underline">{c.name}</Link><p className="text-xs text-muted-foreground">{c.source === "audio" ? "Your recording" : "Spoken message"}{formatIST(c.created_at) ? ` · ${formatIST(c.created_at)}` : ""}</p></TableCell>
                    <TableCell><StatusBadge {...t} hint={c.note ?? undefined} /></TableCell>
                    <TableCell className="tabular text-right">{formatNumber(c.total)}</TableCell>
                    <TableCell className="tabular text-right">{formatNumber(c.answered)}</TableCell>
                    <TableCell className="tabular text-right">{formatNumber(c.missed)}</TableCell>
                    <TableCell className="tabular text-right">{formatNumber(c.failed)}</TableCell>
                    <TableCell className="tabular text-right">{c.spent_paise ? formatPaise(c.spent_paise) : "—"}</TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        )
      ) : log.length === 0 && !calls.isLoading ? (
        <EmptyState icon={Phone} title="No calls yet" description="Every call you make shows up here, with how long it lasted and what it cost." />
      ) : (
        <Table>
          <TableHeader><TableRow><TableHead>When</TableHead><TableHead>Number</TableHead><TableHead>Result</TableHead><TableHead className="text-right">Length</TableHead><TableHead className="text-right">Cost</TableHead></TableRow></TableHeader>
          <TableBody>
            {log.map((c) => {
              const t = callTone[c.status] ?? { tone: "neutral" as Tone, label: c.status };
              return (
                <TableRow key={c.id}>
                  <TableCell className="tabular">{formatIST(c.created_at)}</TableCell>
                  <TableCell className="tabular">{(c.direction === "inbound" ? c.from : c.to) ?? "—"}</TableCell>
                  <TableCell><StatusBadge {...t} /></TableCell>
                  <TableCell className="tabular text-right">{c.duration_sec != null ? formatDuration(c.duration_sec) : "—"}</TableCell>
                  <TableCell className="tabular text-right">{c.cost_paise ? formatPaise(c.cost_paise) : "—"}</TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
    </>
  );
}
