import { useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, Trash2, Workflow } from "lucide-react";
import { toast } from "sonner";
import { useConfirm } from "@/components/app/confirm";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath } from "@/lib/api";
import { formatIST } from "@/lib/format";

export const Route = createFileRoute("/_app/flows/")({ component: FlowsPage });

type Row = { id: string; name: string; status: "draft" | "on" | "off"; steps: number; trigger: string | null; active: number; done: number; updated_at: string; problems: number };

function NewFlow() {
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const create = useMutation({
    mutationFn: () => api<{ id: string }>(orgPath("/flows"), { method: "POST", body: { name } }),
    onSuccess: (r) => navigate({ to: "/flows/$id", params: { id: r.id } }),
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog>
      <DialogTrigger asChild><Button variant="brand"><Plus /> New flow</Button></DialogTrigger>
      <DialogContent className="sm:max-w-md">
        <DialogHeader><DialogTitle>New flow</DialogTitle><DialogDescription>Give it a name. You will start from a small example you can change.</DialogDescription></DialogHeader>
        <form className="grid gap-5" onSubmit={(e) => { e.preventDefault(); if (name.trim()) create.mutate(); }}>
          <div className="space-y-2"><Label htmlFor="fname">Name</Label><Input id="fname" value={name} onChange={(e) => setName(e.target.value)} placeholder="Price enquiry follow-up" autoFocus /></div>
          <Button type="submit" variant="brand" disabled={!name.trim() || create.isPending}>{create.isPending ? "Creating…" : "Create and open"}</Button>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function FlowsPage() {
  const qc = useQueryClient();
  const ask = useConfirm();
  const list = useQuery({ queryKey: ["flows"], queryFn: () => api<{ flows: Row[] }>(orgPath("/flows")) });
  const del = useMutation({ mutationFn: (id: string) => api(orgPath(`/flows/${id}`), { method: "DELETE" }), onSuccess: () => qc.invalidateQueries({ queryKey: ["flows"] }) });
  const rows = list.data?.flows ?? [];
  return (
    <>
      <PageHeader title="Flows" description="Draw what should happen to people: send, wait for a reply, check something, then do the next thing." actions={<NewFlow />} />
      {rows.length === 0 && !list.isLoading ? (
        <EmptyState icon={Workflow} title="No flows yet" description="For example: when someone writes “price”, send the price list, wait a day for a reply, and send a nudge if they stay quiet." action={<NewFlow />} />
      ) : (
        <Table>
          <TableHeader><TableRow><TableHead>Flow</TableHead><TableHead>Starts when</TableHead><TableHead className="text-right">Steps</TableHead><TableHead className="text-right">In it now</TableHead><TableHead className="text-right">Finished</TableHead><TableHead>Status</TableHead><TableHead className="text-right">Edited</TableHead><TableHead><span className="sr-only">Actions</span></TableHead></TableRow></TableHeader>
          <TableBody>
            {rows.map((f) => (
              <TableRow key={f.id}>
                <TableCell className="font-medium"><Link to="/flows/$id" params={{ id: f.id }} className="underline-offset-4 hover:underline">{f.name}</Link></TableCell>
                <TableCell className="text-muted-foreground">{f.trigger ?? "Not set"}</TableCell>
                <TableCell className="tabular text-right">{f.steps}</TableCell>
                <TableCell className="tabular text-right">{f.active}</TableCell>
                <TableCell className="tabular text-right">{f.done}</TableCell>
                <TableCell><StatusBadge tone={f.status === "on" ? "success" : f.status === "off" ? "warning" : "neutral"} label={f.status === "on" ? "On" : f.status === "off" ? "Paused" : f.problems ? "Draft, needs fixes" : "Draft"} /></TableCell>
                <TableCell className="tabular text-right text-muted-foreground">{formatIST(f.updated_at)}</TableCell>
                <TableCell className="text-right"><span className="inline-flex gap-1"><Button asChild size="sm" variant="outline"><Link to="/flows/$id" params={{ id: f.id }}>Open</Link></Button><Button size="icon" variant="ghost" aria-label={`Delete ${f.name}`} onClick={() => ask("People already in it are dropped.", { title: `Delete "${f.name}"?`, confirmLabel: "Delete flow" }).then((ok) => ok && del.mutate(f.id))}><Trash2 /></Button></span></TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </>
  );
}
