import { createFileRoute } from "@tanstack/react-router";
import { PageHeader } from "@/components/app/page-header";
import { SetupChecklist, type SetupStep } from "@/components/app/setup-checklist";
import { EmptyState } from "@/components/app/empty-state";
import { CheckCircle2 } from "lucide-react";

export const Route = createFileRoute("/_app/")({ component: Home });

// Steps are all "not done" until the matching features exist (see docs/SPEC.md §3.1).
const steps: SetupStep[] = [
  { id: "wa", title: "Connect your WhatsApp", hint: "Scan a QR code, like WhatsApp Web.", to: "/settings/whatsapp", done: false },
  { id: "contacts", title: "Add your contacts", hint: "Upload a spreadsheet of people you want to reach.", to: "/contacts", done: false },
  { id: "keys", title: "Add an AI key (optional)", hint: "Only needed if you want an AI agent to talk on calls.", to: "/settings/ai-keys", done: false },
  { id: "credits", title: "Add credits", hint: "Credits pay for phone minutes.", to: "/settings/billing", done: false },
  { id: "campaign", title: "Launch your first campaign", hint: "Send a WhatsApp message or start a call list.", to: "/campaigns", done: false },
];

const kpis = ["Messages sent", "Replies", "Calls", "Minutes", "Connected rate", "Credits used"];

function Home() {
  return (
    <div className="space-y-6">
      <PageHeader title="Home" description="Your numbers will show here once you start sending." />
      <SetupChecklist steps={steps} />
      <section aria-label="Key numbers" className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
        {kpis.map((k) => (
          <div key={k} className="rounded-lg border bg-card p-4">
            <p className="text-sm text-muted-foreground">{k}</p>
            <p className="tabular mt-1 text-2xl font-semibold">—</p>
          </div>
        ))}
      </section>
      <section aria-labelledby="attention-title">
        <h2 id="attention-title" className="mb-2 text-base font-semibold">
          Needs attention
        </h2>
        <EmptyState
          icon={CheckCircle2}
          title="Nothing needs your attention"
          description="Disconnected numbers, failed campaigns and low credits will show up here."
        />
      </section>
    </div>
  );
}
