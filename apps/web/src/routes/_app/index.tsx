import { Link, createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { ArrowRight } from "lucide-react";
import { PageHeader } from "@/components/app/page-header";
import { SetupChecklist, type SetupStep } from "@/components/app/setup-checklist";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { api, orgPath, q, timeAgo, type CampaignRow, type Conversation } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";

export const Route = createFileRoute("/_app/")({ component: Home });

const campaignTone = (s: string): { tone: Tone; label: string } =>
  ({ running: { tone: "success", label: "Sending" }, completed: { tone: "neutral", label: "Finished" }, paused: { tone: "warning", label: "Paused" }, stopped: { tone: "warning", label: "Stopped" }, failed: { tone: "danger", label: "Failed" } } as Record<string, { tone: Tone; label: string }>)[s] ?? { tone: "info", label: "Draft" };

function Home() {
  const report = useQuery(q.report());
  const accounts = useQuery(q.accounts());
  const credits = useQuery(q.credits());
  const keys = useQuery(q.keys());
  const campaigns = useQuery({ queryKey: ["campaigns"], queryFn: () => api<{ campaigns: CampaignRow[] }>(orgPath("/campaigns")) });
  const inbox = useQuery({ queryKey: ["conversations", "open"], queryFn: () => api<{ conversations: Conversation[] }>(orgPath("/conversations?status=open")) });
  const r = report.data;
  const camps = campaigns.data?.campaigns ?? [];
  const waiting = (inbox.data?.conversations ?? []).filter((c) => c.unread_count > 0);

  const steps: SetupStep[] = [
    { id: "wa", title: "Connect your WhatsApp", hint: "Scan a QR code, like WhatsApp Web.", to: "/settings", done: (accounts.data?.accounts ?? []).some((a) => a.status === "connected") },
    { id: "contacts", title: "Add your contacts", hint: "Upload a spreadsheet of people you want to reach.", to: "/contacts", done: (r?.contacts ?? 0) > 0 },
    { id: "credits", title: "Add credits", hint: "Credits pay for messages and phone minutes.", to: "/settings/billing", done: (credits.data?.balance_paise ?? 0) > 0 },
    { id: "campaign", title: "Launch your first campaign", hint: "Send a WhatsApp message to a group.", to: "/campaigns/new", done: camps.length > 0 },
    { id: "keys", title: "Add an AI key (optional)", hint: "Only needed for AI phone agents.", to: "/settings", done: (keys.data?.keys.length ?? 0) > 0 },
  ];
  const required = steps.slice(0, 4);
  const finished = required.every((s) => s.done);
  const stats: [string, string][] = [
    ["Contacts", r ? formatNumber(r.contacts) : "…"],
    ["Messages sent", r ? formatNumber(r.messages_sent) : "…"],
    ["Failed", r ? formatNumber(r.messages_failed) : "…"],
    ["Spent on campaigns", r ? formatPaise(r.spent_paise) : "…"],
  ];
  const disconnected = (accounts.data?.accounts ?? []).filter((a) => ["logged_out", "banned_suspected", "reconnecting"].includes(a.status));
  const lowCredits = credits.data && credits.data.balance_paise > 0 && credits.data.available_paise < 5000;

  return (
    <div className="space-y-8">
      <PageHeader title="Home" description={finished ? "What needs you today, and how things are going." : "Finish these steps to send your first campaign."} />

      {disconnected.length > 0 || lowCredits ? (
        <ul className="space-y-2" aria-label="Needs attention">
          {disconnected.map((a) => (
            <li key={a.id} className="flex items-center justify-between gap-3 rounded-lg bg-destructive/10 px-4 py-3 text-sm">
              <span>{a.display_name ?? "A WhatsApp number"} is not connected, so it cannot send.</span>
              <Button asChild size="sm" variant="outline"><Link to="/settings">Reconnect</Link></Button>
            </li>
          ))}
          {lowCredits ? (
            <li className="flex items-center justify-between gap-3 rounded-lg bg-warning/20 px-4 py-3 text-sm">
              <span>Your credits are running low: {formatPaise(credits.data!.available_paise)} left.</span>
              <Button asChild size="sm" variant="outline"><Link to="/settings/billing">Add credits</Link></Button>
            </li>
          ) : null}
        </ul>
      ) : null}

      {!steps.every((s) => s.done) ? <SetupChecklist steps={steps} /> : null}

      <section aria-label="Key numbers">
        <dl className="grid grid-cols-2 divide-x divide-y overflow-hidden rounded-lg border bg-card md:grid-cols-4 md:divide-y-0">
          {stats.map(([k, v]) => (
            <div key={k} className="px-5 py-4">
              <dt className="text-sm text-muted-foreground">{k}</dt>
              <dd className="tabular mt-1 text-2xl font-semibold tracking-tight">{v}</dd>
            </div>
          ))}
        </dl>
      </section>

      <div className="grid gap-8 lg:grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)]">
        <section aria-labelledby="camp-title">
          <div className="mb-3 flex items-center justify-between">
            <h2 id="camp-title" className="text-base font-semibold">Recent campaigns</h2>
            <Link to="/campaigns" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">View all <ArrowRight className="size-3.5" aria-hidden /></Link>
          </div>
          {camps.length === 0 ? (
            <div className="rounded-lg border border-dashed px-6 py-10 text-center">
              <p className="text-sm font-medium">No campaigns yet</p>
              <p className="mt-1 text-sm text-muted-foreground">Pick who to message, write it once, and we send it slowly.</p>
              <Button asChild variant="brand" size="sm" className="mt-4"><Link to="/campaigns/new">Create a campaign</Link></Button>
            </div>
          ) : (
            <ul className="divide-y overflow-hidden rounded-lg border bg-card">
              {camps.slice(0, 5).map((c) => (
                <li key={c.id} className="flex items-center gap-4 px-4 py-3">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-medium">{c.name}</p>
                    <p className="tabular text-xs text-muted-foreground">{formatNumber(c.sent)} sent · {formatNumber(c.failed)} failed{c.pending > 0 ? ` · ${formatNumber(c.pending)} waiting` : ""}</p>
                  </div>
                  <StatusBadge {...campaignTone(c.status)} />
                </li>
              ))}
            </ul>
          )}
        </section>

        <section aria-labelledby="inbox-title">
          <div className="mb-3 flex items-center justify-between">
            <h2 id="inbox-title" className="text-base font-semibold">Waiting for a reply</h2>
            <Link to="/inbox" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">Open inbox <ArrowRight className="size-3.5" aria-hidden /></Link>
          </div>
          {waiting.length === 0 ? (
            <div className="rounded-lg border border-dashed px-6 py-10 text-center text-sm text-muted-foreground">You are all caught up.</div>
          ) : (
            <ul className="divide-y overflow-hidden rounded-lg border bg-card">
              {waiting.slice(0, 5).map((c) => (
                <li key={c.id}>
                  <Link to="/inbox" className="flex items-center gap-3 px-4 py-3 transition-colors hover:bg-accent/50">
                    <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-semibold" aria-hidden>{(c.contact_name ?? c.phone_e164).replace("+", "")[0]}</span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium">{c.contact_name ?? c.phone_e164}</span>
                      <span className="block truncate text-sm text-muted-foreground">{c.preview}</span>
                    </span>
                    <span className="tabular text-xs text-muted-foreground">{timeAgo(c.last_message_at)}</span>
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}
