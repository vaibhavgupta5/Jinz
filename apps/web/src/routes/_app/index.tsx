import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/app/page-header";
import { SetupChecklist, type SetupStep } from "@/components/app/setup-checklist";
import { api, orgPath, q } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/")({ component: Home });

function Home() {
  const report = useQuery(q.report());
  const accounts = useQuery(q.accounts());
  const credits = useQuery(q.credits());
  const keys = useQuery(q.keys());
  const campaigns = useQuery({ queryKey: ["campaigns"], queryFn: () => api<{ campaigns: unknown[] }>(orgPath("/campaigns")) });
  const r = report.data;

  const steps: SetupStep[] = [
    { id: "wa", title: "Connect your WhatsApp", hint: "Scan a QR code, like WhatsApp Web.", to: "/settings", done: (accounts.data?.accounts ?? []).some((a) => a.status === "connected") },
    { id: "contacts", title: "Add your contacts", hint: "Upload a spreadsheet of people you want to reach.", to: "/contacts", done: (r?.contacts ?? 0) > 0 },
    { id: "credits", title: "Add credits", hint: "Credits pay for messages and phone minutes.", to: "/settings/billing", done: (credits.data?.balance_paise ?? 0) > 0 },
    { id: "campaign", title: "Launch your first campaign", hint: "Send a WhatsApp message to a group.", to: "/campaigns/new", done: (campaigns.data?.campaigns.length ?? 0) > 0 },
    { id: "keys", title: "Add an AI key (optional)", hint: "Only needed for AI phone agents.", to: "/settings", done: (keys.data?.keys.length ?? 0) > 0 },
  ];
  const finished = steps.every((s) => s.done);
  const stats = [
    ["Contacts", r ? formatNumber(r.contacts) : "…"],
    ["Messages sent", r ? formatNumber(r.messages_sent) : "…"],
    ["Failed", r ? formatNumber(r.messages_failed) : "…"],
    ["Spent on campaigns", r ? formatPaise(r.spent_paise) : "…"],
  ];
  const disconnected = (accounts.data?.accounts ?? []).filter((a) => a.status !== "connected" && a.status !== "pending_qr");
  const lowCredits = credits.data && credits.data.balance_paise > 0 && credits.data.available_paise < 5000;

  return (
    <div className="space-y-6">
      <PageHeader title="Home" description={finished ? "Here is how things are going." : "Finish these steps to send your first campaign."} />
      {disconnected.length > 0 || lowCredits ? (
        <ul className="space-y-1" aria-label="Needs attention">
          {disconnected.map((a) => <li key={a.id} className="rounded-md bg-destructive/10 px-3 py-2 text-sm">{a.display_name ?? "A WhatsApp number"} is disconnected. Reconnect it in Settings.</li>)}
          {lowCredits ? <li className="rounded-md bg-warning/20 px-3 py-2 text-sm">Your credits are running low ({formatPaise(credits.data!.available_paise)} left).</li> : null}
        </ul>
      ) : null}
      {!finished ? <SetupChecklist steps={steps} /> : null}
      <section aria-label="Key numbers">
        <dl className="grid grid-cols-2 divide-x divide-y rounded-lg border bg-card md:grid-cols-4 md:divide-y-0">
          {stats.map(([k, v]) => (
            <div key={k} className="px-4 py-3">
              <dt className="text-sm text-muted-foreground">{k}</dt>
              <dd className="tabular mt-0.5 text-xl font-semibold">{v}</dd>
            </div>
          ))}
        </dl>
      </section>
    </div>
  );
}
