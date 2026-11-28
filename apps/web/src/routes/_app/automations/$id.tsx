import { createFileRoute } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { AutomationForm } from "@/components/app/automation-form";
import { api, orgPath, type Automation } from "@/lib/api";

export const Route = createFileRoute("/_app/automations/$id")({ component: Edit });

function Edit() {
  const { id } = Route.useParams();
  const a = useQuery({ queryKey: ["automation", id], queryFn: () => api<Automation & { active: number }>(orgPath(`/automations/${id}`)), staleTime: 0, gcTime: 0 });
  if (a.isError) return <p role="alert" className="text-sm text-destructive">{(a.error as Error).message}</p>;
  if (!a.data) return <p className="text-sm text-muted-foreground">Loading…</p>;
  const d = a.data;
  return (
    <AutomationForm
      key={d.id}
      init={{
        id: d.id,
        name: d.name,
        kind: d.trigger.type === "keyword" ? "keyword" : "new_contact",
        words: (d.trigger.words ?? []).join(", "),
        match: d.trigger.match === "exact" ? "exact" : "contains",
        steps: d.steps as never,
      }}
    />
  );
}
