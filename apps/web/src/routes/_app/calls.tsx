import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { Phone } from "lucide-react";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type CallRow } from "@/lib/api";
import { formatDuration, formatIST, formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/calls")({ component: CallsPage });

function CallsPage() {
  const list = useQuery({ queryKey: ["calls"], queryFn: () => api<{ calls: CallRow[] }>(orgPath("/calls")), refetchInterval: 10000 });
  const rows = list.data?.calls ?? [];
  return (
    <>
      <PageHeader title="Calls" description="Every phone call, with who handled it and what happened." />
      {rows.length === 0 && !list.isLoading ? (
        <EmptyState icon={Phone} title="No calls yet" description="Phone calling is not connected yet. When it is, calls, recordings and summaries will show up here." />
      ) : (
        <Table>
          <TableHeader><TableRow><TableHead>When</TableHead><TableHead>Number</TableHead><TableHead>Handled by</TableHead><TableHead>Result</TableHead><TableHead className="text-right">Length</TableHead><TableHead className="text-right">Cost</TableHead></TableRow></TableHeader>
          <TableBody>
            {rows.map((c) => (
              <TableRow key={c.id}>
                <TableCell className="tabular">{formatIST(c.created_at)}</TableCell>
                <TableCell className="tabular">{(c.direction === "inbound" ? c.from : c.to) ?? "—"}</TableCell>
                <TableCell>{c.handled_by === "ai" ? "AI agent" : c.handled_by === "human" ? "Team member" : "—"}</TableCell>
                <TableCell>{c.summary ?? c.status}</TableCell>
                <TableCell className="tabular text-right">{c.duration_sec != null ? formatDuration(c.duration_sec) : "—"}</TableCell>
                <TableCell className="tabular text-right">{formatPaise(c.cost_paise)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </>
  );
}
