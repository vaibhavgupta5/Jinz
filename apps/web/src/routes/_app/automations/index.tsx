import { useConfirm } from "@/components/app/confirm";
import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, Trash2, Zap } from "lucide-react";
import { toast } from "sonner";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { api, orgPath, q, type Automation } from "@/lib/api";

export const Route = createFileRoute("/_app/automations/")({ component: AutomationsPage });

function span(m: number): string {
  if (m % 1440 === 0) return `${m / 1440} ${m === 1440 ? "day" : "days"}`;
  if (m % 60 === 0) return `${m / 60} ${m === 60 ? "hour" : "hours"}`;
  return `${m} min`;
}

export function describe(a: Pick<Automation, "trigger" | "steps">): string {
  const when = a.trigger.type === "keyword" ? `Someone writes "${(a.trigger.words ?? []).join('" or "')}"` : "A new person messages you";
  const what = a.steps.map((s) => (s.type === "send" ? "send a message" : s.type === "wait" ? `wait ${span(s.minutes ?? 0)}` : `tag "${s.tag}"`)).join(", then ");
  return `${when} → ${what}`;
}

function AutomationsPage() {
  const ask = useConfirm();
  const qc = useQueryClient();
  const list = useQuery(q.automations());
  const refresh = () => qc.invalidateQueries({ queryKey: ["automations"] });
  const toggle = useMutation({
    mutationFn: ({ id, on }: { id: string; on: boolean }) => api(orgPath(`/automations/${id}`), { method: "PATCH", body: { status: on ? "on" : "off" } }),
    onSuccess: refresh,
    onError: (e) => toast.error((e as Error).message),
  });
  const del = useMutation({ mutationFn: (id: string) => api(orgPath(`/automations/${id}`), { method: "DELETE" }), onSuccess: refresh });
  const rows = list.data?.automations ?? [];

  return (
    <>
      <PageHeader
        title="Automations"
        description="Reply and follow up automatically, even at 2 AM."
        actions={<Button asChild variant="brand"><Link to="/automations/new"><Plus /> New automation</Link></Button>}
      />
      {rows.length === 0 && !list.isLoading ? (
        <EmptyState icon={Zap} title="No automations yet" description="For example: when someone writes “price”, send your price list, then check in the next day." action={<Button asChild variant="brand"><Link to="/automations/new">Create one</Link></Button>} />
      ) : (
        <ul className="divide-y rounded-lg border bg-card">
          {rows.map((a) => (
            <li key={a.id} className="flex items-center gap-4 px-4 py-3">
              <div className="min-w-0 flex-1">
                <Link to="/automations/$id" params={{ id: a.id }} className="text-sm font-medium underline-offset-4 hover:underline">{a.name}</Link>
                <p className="truncate text-sm text-muted-foreground">{describe(a)}</p>
              </div>
              <Button asChild variant="outline" size="sm"><Link to="/automations/$id" params={{ id: a.id }}>Edit</Link></Button>
              <span className="tabular hidden text-sm text-muted-foreground sm:inline">{a.runs} {a.runs === 1 ? "run" : "runs"}</span>
              <Switch checked={a.status === "on"} onCheckedChange={(on) => toggle.mutate({ id: a.id, on })} aria-label={`${a.name} is ${a.status === "on" ? "on" : "off"}`} />
              <Button variant="ghost" size="icon" aria-label={`Delete ${a.name}`} onClick={() => ask("People already in it finish their steps.", { title: `Delete "${a.name}"?`, confirmLabel: "Delete" }).then((ok) => ok && del.mutate(a.id))}><Trash2 /></Button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
