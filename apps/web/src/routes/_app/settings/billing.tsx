import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { useState } from "react";
import { toast } from "sonner";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, orgPath, q } from "@/lib/api";
import { useQueryClient } from "@tanstack/react-query";
import { formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/settings/billing")({ component: Billing });

function Billing() {
  const qc = useQueryClient();
  const credits = useQuery(q.credits());
  const cfg = useQuery({ queryKey: ["pay-config"], queryFn: () => api<{ payments_enabled: boolean }>("/payments/config"), staleTime: Infinity });
  const [rupees, setRupees] = useState("1000");
  const [busy, setBusy] = useState(false);
  const b = credits.data;
  const gst = Math.round((Number(rupees) * 18) / 118);

  async function pay() {
    setBusy(true);
    try {
      if (!(window as unknown as { Razorpay?: unknown }).Razorpay) {
        await new Promise<void>((ok, bad) => { const sc = document.createElement("script"); sc.src = "https://checkout.razorpay.com/v1/checkout.js"; sc.onload = () => ok(); sc.onerror = () => bad(new Error("We could not load the payment window. Check your internet and try again.")); document.body.appendChild(sc); });
      }
      const o = await api<{ order_id: string; key_id: string; amount_paise: number }>(orgPath("/payments/order"), { method: "POST", body: { amount_rupees: Number(rupees) } });
      const Rz = (window as unknown as { Razorpay: new (o: unknown) => { open(): void } }).Razorpay;
      new Rz({
        key: o.key_id, amount: o.amount_paise, currency: "INR", order_id: o.order_id, name: "Jinz", description: "Credits",
        handler: async (r: { razorpay_order_id: string; razorpay_payment_id: string; razorpay_signature: string }) => {
          try {
            await api(orgPath("/payments/verify"), { method: "POST", body: { order_id: r.razorpay_order_id, payment_id: r.razorpay_payment_id, signature: r.razorpay_signature } });
            toast.success("Credits added");
            qc.invalidateQueries({ queryKey: ["credits"] });
          } catch (e) { toast.error((e as Error).message); }
        },
      }).open();
    } catch (e) { toast.error((e as Error).message); }
    setBusy(false);
  }
  return (
    <>
      <PageHeader title="Credits" description="Credits pay for your WhatsApp messages. You only pay for what is used." />
      <div className="max-w-xl space-y-6">
        <dl className="divide-y rounded-lg border bg-card text-sm">
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Available</dt><dd className="tabular text-lg font-semibold">{b ? formatPaise(b.available_paise) : "…"}</dd></div>
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Reserved for running campaigns</dt><dd className="tabular font-medium">{b ? formatPaise(b.held_paise) : "…"}</dd></div>
          <div className="flex justify-between px-4 py-3"><dt className="text-muted-foreground">Total balance</dt><dd className="tabular font-medium">{b ? formatPaise(b.balance_paise) : "…"}</dd></div>
        </dl>
        <div className="rounded-lg border bg-card p-4">
          <h2 className="text-sm font-semibold">Add credits</h2>
          {cfg.data?.payments_enabled ? (
            <form className="mt-4 space-y-4" onSubmit={(e) => { e.preventDefault(); pay(); }}>
              <div className="space-y-2">
                <Label htmlFor="amt">Amount to pay (₹, includes 18% GST)</Label>
                <Input id="amt" type="number" min={100} max={50000} step={100} value={rupees} onChange={(e) => setRupees(e.target.value)} className="w-40" />
              </div>
              <p className="tabular text-sm text-muted-foreground">You get ₹{(Number(rupees) - gst).toLocaleString("en-IN")} in credits. GST is ₹{gst.toLocaleString("en-IN")}.</p>
              <Button type="submit" variant="brand" disabled={busy || !(Number(rupees) >= 100 && Number(rupees) <= 50000)}>{busy ? "Opening…" : "Pay with UPI or card"}</Button>
            </form>
          ) : (
            <>
              <p className="mt-2 text-sm text-muted-foreground">Paying online is not switched on yet, because the payment account is not connected. Reserved credits are returned automatically if a campaign stops early.</p>
              <Button className="mt-3" variant="brand" disabled>Pay with UPI or card</Button>
            </>
          )}
        </div>
      </div>
    </>
  );
}
