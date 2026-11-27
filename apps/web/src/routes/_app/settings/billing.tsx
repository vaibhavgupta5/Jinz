import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { q } from "@/lib/api";
import { formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/settings/billing")({ component: Billing });

function Billing() {
  const credits = useQuery(q.credits());
  const b = credits.data;
  return (
    <>
      <PageHeader title="Credits" description="Credits pay for messages and calls. You only pay for what is used." />
      <div className="max-w-xl space-y-4">
        <dl className="divide-y rounded-lg border bg-card text-sm">
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Available</dt><dd className="tabular text-lg font-semibold">{b ? formatPaise(b.available_paise) : "…"}</dd></div>
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Reserved for running campaigns</dt><dd className="tabular font-medium">{b ? formatPaise(b.held_paise) : "…"}</dd></div>
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Total balance</dt><dd className="tabular font-medium">{b ? formatPaise(b.balance_paise) : "…"}</dd></div>
        </dl>
        <div className="rounded-lg border bg-card p-4">
          <h2 className="text-sm font-semibold">Add credits</h2>
          <p className="mt-1 text-sm text-muted-foreground">Paying with UPI or card is not switched on yet, because the payment account is still being set up. Reserved credits are returned automatically if a campaign stops early.</p>
          <Button className="mt-3" variant="brand" disabled>Pay with UPI or card</Button>
        </div>
      </div>
    </>
  );
}
