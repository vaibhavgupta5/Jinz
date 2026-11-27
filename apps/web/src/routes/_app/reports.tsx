import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/app/page-header";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type CampaignRow } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/reports")({ component: Reports });

function Reports() {
  const list = useQuery({ queryKey: ["campaigns"], queryFn: () => api<{ campaigns: CampaignRow[] }>(orgPath("/campaigns")) });
  const rows = (list.data?.campaigns ?? []).filter((c) => c.status !== "draft");
  const pct = (c: CampaignRow) => { const t = c.sent + c.failed; return t ? `${Math.round((c.sent / t) * 100)}%` : "—"; };
  return (
    <>
      <PageHeader title="Reports" description="What each campaign sent and what it cost." />
      {rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">Results show up here after your first campaign runs.</p>
      ) : (
        <Table>
          <TableHeader><TableRow><TableHead>Campaign</TableHead><TableHead className="text-right">Sent</TableHead><TableHead className="text-right">Failed</TableHead><TableHead className="text-right">Skipped</TableHead><TableHead className="text-right">Delivered</TableHead><TableHead className="text-right">Cost</TableHead></TableRow></TableHeader>
          <TableBody>
            {rows.map((c) => (
              <TableRow key={c.id}>
                <TableCell className="font-medium">{c.name}</TableCell>
                <TableCell className="tabular text-right">{formatNumber(c.sent)}</TableCell>
                <TableCell className="tabular text-right">{formatNumber(c.failed)}</TableCell>
                <TableCell className="tabular text-right">{formatNumber(c.skipped)}</TableCell>
                <TableCell className="tabular text-right">{pct(c)}</TableCell>
                <TableCell className="tabular text-right">{formatPaise(c.spent_paise)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </>
  );
}
