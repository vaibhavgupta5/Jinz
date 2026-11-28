import "@xyflow/react/dist/style.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { addEdge, Background, Controls, MarkerType, ReactFlow, ReactFlowProvider, useReactFlow, useEdgesState, useNodesState, type Connection, type Edge } from "@xyflow/react";
import { ArrowLeft, CircleAlert, FlaskConical, ListChecks, Plus, Wand2 } from "lucide-react";
import { useTheme } from "next-themes";
import { toast } from "sonner";
import { Inspector } from "@/components/flow/inspector";
import { StepNode } from "@/components/flow/step-node";
import { AvatarInitial } from "@/components/app/avatar-initial";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, orgPath, q, type Contact } from "@/lib/api";
import { formatIST } from "@/lib/format";
import { fromGraph, groups, isTrigger, layout, meta, newId, toGraph, type FlowNode, type Kind, type Problem, type StepData } from "@/lib/flows";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/flows/$id")({ component: () => <ReactFlowProvider><Editor /></ReactFlowProvider> });

type Flow = { id: string; name: string; status: "draft" | "on" | "off"; graph: Parameters<typeof fromGraph>[0]; settings: { account_id?: string }; problems: Problem[] };
type Run = { id: string; node_id: string | null; status: string; wake_at: string | null; note: string | null; steps: number; name: string | null; phone: string; started_at: string; updated_at: string };

const nodeTypes = Object.fromEntries((Object.keys(meta) as Kind[]).map((k) => [k, StepNode]));
const runTone: Record<string, { tone: Tone; label: string }> = { running: { tone: "success", label: "In the flow" }, waiting: { tone: "info", label: "Waiting" }, done: { tone: "neutral", label: "Finished" }, stopped: { tone: "warning", label: "Stopped" }, failed: { tone: "danger", label: "Problem" } };

function Editor() {
  const { id } = Route.useParams();
  const qc = useQueryClient();
  const { resolvedTheme } = useTheme();
  const rf = useReactFlow();
  const flow = useQuery({ queryKey: ["flow", id], queryFn: () => api<Flow>(orgPath(`/flows/${id}`)), staleTime: 0, gcTime: 0, refetchOnWindowFocus: false });
  const accounts = useQuery(q.accounts());
  const contacts = useQuery({ queryKey: ["contacts", "all"], queryFn: () => api<{ contacts: (Contact & { fields?: Record<string, string> })[] }>(orgPath("/contacts?limit=200")) });
  const [nodes, setNodes, onNodesChange] = useNodesState<FlowNode>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const [name, setName] = useState("");
  const [accountId, setAccountId] = useState<string>("");
  const [selected, setSelected] = useState<string | null>(null);
  const [problems, setProblems] = useState<Problem[]>([]);
  const [dirty, setDirty] = useState(false);
  const [tab, setTab] = useState<"build" | "runs">("build");
  const [testOpen, setTestOpen] = useState(false);
  const loaded = useRef(false);

  useEffect(() => {
    const f = flow.data;
    if (!f || loaded.current) return;
    loaded.current = true;
    const g = fromGraph(f.graph);
    setNodes(g.nodes);
    setEdges(g.edges);
    setName(f.name);
    setAccountId(f.settings?.account_id ?? "");
    setProblems(f.problems);
  }, [flow.data, setNodes, setEdges]);

  const mark = useCallback(() => setDirty(true), []);
  const fieldKeys = useMemo(() => {
    const k = new Set<string>();
    for (const c of contacts.data?.contacts ?? []) for (const key of Object.keys(c.fields ?? {})) k.add(key);
    return [...k].slice(0, 8);
  }, [contacts.data]);

  const save = useMutation({
    mutationFn: () => api<{ problems: Problem[] }>(orgPath(`/flows/${id}`), { method: "PUT", body: { name, graph: toGraph(nodes, edges), settings: accountId ? { account_id: accountId } : {} } }),
    onSuccess: (r) => { setProblems(r.problems); setDirty(false); toast.success(r.problems.length ? "Saved. Some steps still need attention." : "Saved"); qc.invalidateQueries({ queryKey: ["flows"] }); },
    onError: (e) => toast.error((e as Error).message),
  });
  const toggle = useMutation({
    mutationFn: (status: "on" | "off") => api(orgPath(`/flows/${id}`), { method: "PATCH", body: { status } }),
    onSuccess: async () => { await qc.invalidateQueries({ queryKey: ["flows"] }); loaded.current = true; flow.refetch(); },
    onError: (e) => toast.error((e as Error).message),
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); if (dirty) save.mutate(); } };
    const warn = (e: BeforeUnloadEvent) => { if (dirty) e.preventDefault(); };
    window.addEventListener("keydown", onKey);
    window.addEventListener("beforeunload", warn);
    return () => { window.removeEventListener("keydown", onKey); window.removeEventListener("beforeunload", warn); };
  }, [dirty, save]);

  const onConnect = useCallback((c: Connection) => {
    setEdges((es) => addEdge({ ...c, id: `e-${Math.random().toString(36).slice(2, 8)}`, type: "smoothstep", markerEnd: { type: MarkerType.ArrowClosed } }, es.filter((e) => !(e.source === c.source && (e.sourceHandle ?? "out") === (c.sourceHandle ?? "out")))));
    mark();
  }, [setEdges, mark]);

  const add = (kind: Kind) => {
    if (isTrigger(kind) && nodes.some((n) => isTrigger(n.type ?? ""))) { toast.error("A flow can only have one starting step. Delete the current one first."); return; }
    const id2 = newId(kind);
    const bounds = document.querySelector(".react-flow")?.getBoundingClientRect();
    const pos = rf.screenToFlowPosition({ x: (bounds?.left ?? 0) + (bounds?.width ?? 600) / 2 - 130, y: (bounds?.top ?? 0) + (bounds?.height ?? 400) / 2 - 40 });
    setNodes((ns) => [...ns.map((n) => ({ ...n, selected: false })), { id: id2, type: kind, position: pos, data: { ...meta[kind].data }, selected: true } as FlowNode]);
    setSelected(id2);
    mark();
  };

  const sel = nodes.find((n) => n.id === selected) ?? null;
  const problemsByNode = useMemo(() => { const m = new Map<string, string[]>(); for (const p of problems) if (p.node_id) m.set(p.node_id, [...(m.get(p.node_id) ?? []), p.message]); return m; }, [problems]);
  const shown = useMemo(() => nodes.map((n) => ({ ...n, data: { ...n.data, __problems: problemsByNode.get(n.id) } })), [nodes, problemsByNode]);
  const runs = useQuery({ queryKey: ["flow-runs", id], queryFn: () => api<{ counts: Record<string, number>; runs: Run[] }>(orgPath(`/flows/${id}/runs`)), refetchInterval: 5000 });
  const f = flow.data;

  if (flow.isError) return <p role="alert" className="text-sm text-destructive">{(flow.error as Error).message}</p>;
  if (!f) return <p className="text-sm text-muted-foreground">Loading…</p>;
  const status = f.status;
  const connected = (accounts.data?.accounts ?? []).filter((a) => a.status === "connected");
  const active = (runs.data?.counts.running ?? 0) + (runs.data?.counts.waiting ?? 0);

  return (
    <div className="-mx-4 -my-6 flex h-[calc(100svh-3.5rem)] min-h-[32rem] flex-col md:-mx-8 md:-my-8">
      <header className="flex flex-wrap items-center gap-3 border-b bg-background px-4 py-2.5">
        <Link to="/flows" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-4" aria-hidden /> Flows</Link>
        <Input aria-label="Flow name" value={name} onChange={(e) => { setName(e.target.value); mark(); }} className="h-9 max-w-64 font-medium" />
        <StatusBadge tone={status === "on" ? "success" : status === "off" ? "warning" : "neutral"} label={status === "on" ? "On" : status === "off" ? "Paused" : "Draft"} />
        {dirty ? <span className="text-xs text-muted-foreground">Unsaved changes</span> : null}
        <div role="tablist" aria-label="View" className="ml-2 flex gap-1 rounded-md bg-muted p-0.5 text-sm">
          {([["build", "Build"], ["runs", `People${active ? ` (${active})` : ""}`]] as const).map(([t, l]) => <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)} className={cn("rounded px-3 py-1 transition-colors", tab === t ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>{l}</button>)}
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {problems.length > 0 ? <span className="inline-flex items-center gap-1.5 text-sm text-destructive"><CircleAlert className="size-4" aria-hidden /> {problems.length} to fix</span> : <span className="inline-flex items-center gap-1.5 text-sm text-muted-foreground"><ListChecks className="size-4" aria-hidden /> Ready</span>}
          <Button variant="outline" size="sm" onClick={() => { setNodes((ns) => layout(ns, edges)); mark(); setTimeout(() => rf.fitView({ padding: 0.2 }), 50); }}><Wand2 /> Tidy up</Button>
          <Button variant="outline" size="sm" disabled={dirty || problems.length > 0} onClick={() => setTestOpen(true)} title={dirty ? "Save first" : problems.length ? "Fix the problems first" : undefined}><FlaskConical /> Test</Button>
          <Button variant="outline" size="sm" disabled={!dirty || save.isPending} onClick={() => save.mutate()}>{save.isPending ? "Saving…" : "Save"}</Button>
          {status === "on" ? <Button variant="outline" size="sm" onClick={() => toggle.mutate("off")}>Pause</Button> : <Button variant="brand" size="sm" disabled={dirty || problems.length > 0 || toggle.isPending} onClick={() => toggle.mutate("on")} title={dirty ? "Save first" : problems.length ? "Fix the problems first" : undefined}>Turn on</Button>}
        </div>
      </header>

      {status === "on" ? <p role="status" className="border-b bg-warning/20 px-4 py-1.5 text-sm">This flow is on. Changes apply to people who reach a step after you save.</p> : null}

      {tab === "build" ? (
        <div className="grid min-h-0 flex-1 md:grid-cols-[13.5rem_minmax(0,1fr)_19rem]">
          <aside aria-label="Add a step" className="hidden overflow-y-auto border-r bg-card p-3 md:block">
            {groups.map((g) => (
              <div key={g} className="mb-4">
                <p className="mb-1.5 px-1 text-xs font-medium text-muted-foreground">{g === "Start" ? "How it starts" : g === "Do" ? "Do something" : g === "Wait" ? "Wait" : g === "Decide" ? "Decide" : "Finish"}</p>
                <ul className="space-y-1">
                  {(Object.keys(meta) as Kind[]).filter((k) => meta[k].group === g).map((k) => { const I = meta[k].icon; return (
                    <li key={k}><button type="button" onClick={() => add(k)} className="group flex w-full items-center gap-2.5 rounded-md border border-transparent px-2 py-1.5 text-left text-sm transition-colors hover:border-border hover:bg-accent/60"><I className="size-4 text-muted-foreground group-hover:text-foreground" aria-hidden /><span className="flex-1">{meta[k].title}</span><Plus className="size-3.5 text-muted-foreground opacity-0 group-hover:opacity-100" aria-hidden /></button></li>
                  ); })}
                </ul>
              </div>
            ))}
          </aside>

          <div className="relative min-h-0">
            <ReactFlow
              nodes={shown}
              edges={edges}
              nodeTypes={nodeTypes}
              onNodesChange={(c) => { onNodesChange(c); if (c.some((x) => x.type === "position" || x.type === "remove")) mark(); }}
              onEdgesChange={(c) => { onEdgesChange(c); if (c.some((x) => x.type === "remove")) mark(); }}
              onConnect={onConnect}
              onSelectionChange={({ nodes: s }) => setSelected(s[0]?.id ?? null)}
              deleteKeyCode={["Backspace", "Delete"]}
              fitView
              fitViewOptions={{ padding: 0.25, maxZoom: 1 }}
              minZoom={0.3}
              colorMode={resolvedTheme === "dark" ? "dark" : "light"}
              defaultEdgeOptions={{ type: "smoothstep", markerEnd: { type: MarkerType.ArrowClosed } }}
              proOptions={{ hideAttribution: true }}
            >
              <Background gap={20} size={1} />
              <Controls showInteractive={false} />
            </ReactFlow>
            <p className="pointer-events-none absolute bottom-3 left-1/2 hidden -translate-x-1/2 rounded-md bg-background/90 px-3 py-1.5 text-xs text-muted-foreground shadow-sm ring-1 ring-border md:block">Drag from the dot under a step to the next one. Select a step to edit it.</p>
          </div>

          <aside aria-label="Step settings" className="overflow-y-auto border-l bg-card p-4">
            {sel ? (
              <Inspector node={sel} fieldKeys={fieldKeys} onChange={(d: StepData) => { setNodes((ns) => ns.map((n) => (n.id === sel.id ? { ...n, data: d } : n))); mark(); }} onDelete={() => { setNodes((ns) => ns.filter((n) => n.id !== sel.id)); setEdges((es) => es.filter((e) => e.source !== sel.id && e.target !== sel.id)); setSelected(null); mark(); }} />
            ) : (
              <div className="space-y-6">
                <div><h2 className="text-sm font-semibold">This flow</h2><p className="mt-1 text-sm text-muted-foreground">Select a step to change it, or add one from the left.</p></div>
                <div className="space-y-2">
                  <Label htmlFor="acct">Send messages from</Label>
                  <select id="acct" value={accountId} onChange={(e) => { setAccountId(e.target.value); mark(); }} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground">
                    <option value="">Whichever number the person wrote to</option>
                    {connected.map((a) => <option key={a.id} value={a.id}>{a.display_name ?? "WhatsApp"} · {a.phone_e164}</option>)}
                  </select>
                  <p className="text-xs text-muted-foreground">When a flow starts from a message, we reply from the same number. Flows that start at a set time need a number here.</p>
                </div>
                {problems.length > 0 ? (
                  <div className="space-y-2"><h3 className="text-sm font-semibold">To fix before turning on</h3>
                    <ul className="space-y-1.5">{problems.map((p, i) => <li key={i}><button type="button" onClick={() => { if (p.node_id) { setSelected(p.node_id); setNodes((ns) => ns.map((n) => ({ ...n, selected: n.id === p.node_id }))); rf.fitView({ nodes: [{ id: p.node_id }], padding: 1.5, duration: 300 }); } }} className="w-full rounded-md bg-destructive/10 px-3 py-2 text-left text-sm text-destructive transition-colors hover:bg-destructive/15">{p.message}</button></li>)}</ul>
                  </div>
                ) : null}
              </div>
            )}
          </aside>
        </div>
      ) : (
        <RunsPanel flowId={id} runs={runs.data?.runs ?? []} counts={runs.data?.counts ?? {}} titleOf={(nid) => { const n = nodes.find((x) => x.id === nid); return n ? meta[n.type as Kind].title : "Finished"; }} />
      )}

      <TestDialog open={testOpen} onClose={() => setTestOpen(false)} flowId={id} contacts={contacts.data?.contacts ?? []} onStarted={() => { setTab("runs"); qc.invalidateQueries({ queryKey: ["flow-runs", id] }); }} />
    </div>
  );
}

function TestDialog({ open, onClose, flowId, contacts, onStarted }: { open: boolean; onClose: () => void; flowId: string; contacts: Contact[]; onStarted: () => void }) {
  const [pick, setPick] = useState("");
  const run = useMutation({
    mutationFn: () => api(orgPath(`/flows/${flowId}/test`), { method: "POST", body: { contact_id: pick } }),
    onSuccess: () => { toast.success("Started for that person"); onClose(); onStarted(); },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { if (!o) onClose(); }}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader><DialogTitle>Try it on one person</DialogTitle><DialogDescription>They go through the flow right now, even if it is paused. Use a contact that is your own number, so you see what people see.</DialogDescription></DialogHeader>
        <div className="space-y-2"><Label htmlFor="who">Who</Label>
          <select id="who" value={pick} onChange={(e) => setPick(e.target.value)} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground"><option value="">Choose a contact</option>{contacts.map((c) => <option key={c.id} value={c.id}>{c.name ?? c.phone_e164} · {c.phone_e164}</option>)}</select></div>
        <Button variant="brand" disabled={!pick || run.isPending} onClick={() => run.mutate()}>{run.isPending ? "Starting…" : "Start the test"}</Button>
      </DialogContent>
    </Dialog>
  );
}

function RunsPanel({ flowId, runs, counts, titleOf }: { flowId: string; runs: Run[]; counts: Record<string, number>; titleOf: (id: string | null) => string }) {
  const [open, setOpen] = useState<Run | null>(null);
  const events = useQuery({ queryKey: ["flow-events", open?.id], queryFn: () => api<{ events: { node_id: string | null; event: string; detail: { text?: string; tag?: string; until?: string; note?: string }; at: string }[] }>(orgPath(`/flows/${flowId}/runs/${open!.id}/events`)), enabled: !!open });
  const say = (e: { event: string; detail: { text?: string; tag?: string; until?: string; note?: string } }) => ({ sent: `Sent: “${e.detail.text ?? ""}”`, wait: `Waiting until ${e.detail.until ? formatIST(e.detail.until) : "later"}`, wait_reply: `Waiting for a reply until ${e.detail.until ? formatIST(e.detail.until) : "later"}`, replied: "They replied", timeout: "No reply in time", yes: "Check was yes", no: "Check was no", group_a: "Went to group A", group_b: "Went to group B", tag_added: `Added tag “${e.detail.tag ?? ""}”`, tag_removed: `Removed tag “${e.detail.tag ?? ""}”`, done: "Finished", stopped: `Stopped. ${e.detail.note ?? ""}`, failed: `Problem. ${e.detail.note ?? ""}` } as Record<string, string>)[e.event] ?? e.event;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-6">
      <dl className="mb-6 grid max-w-2xl grid-cols-4 divide-x overflow-hidden rounded-lg border bg-card">
        {[["In the flow", (counts.running ?? 0) + (counts.waiting ?? 0)], ["Finished", counts.done ?? 0], ["Stopped", counts.stopped ?? 0], ["Problems", counts.failed ?? 0]].map(([k, v]) => <div key={k} className="px-4 py-3"><dt className="text-xs text-muted-foreground">{k}</dt><dd className="tabular mt-0.5 text-lg font-semibold">{v}</dd></div>)}
      </dl>
      {runs.length === 0 ? <p className="rounded-lg border border-dashed px-6 py-12 text-center text-sm text-muted-foreground">No one has been through this flow yet. When it is on, people show up here as they enter.</p> : (
        <ul className="max-w-4xl divide-y overflow-hidden rounded-lg border bg-card">
          {runs.map((r) => (
            <li key={r.id}>
              <button type="button" onClick={() => setOpen(r)} className="flex w-full items-center gap-4 px-4 py-3 text-left transition-colors hover:bg-accent/50">
                <AvatarInitial name={r.name ?? r.phone} />
                <span className="min-w-0 flex-1"><span className="block truncate text-sm font-medium">{r.name ?? r.phone}</span><span className="block truncate text-xs text-muted-foreground">{r.status === "waiting" || r.status === "running" ? `At: ${titleOf(r.node_id)}${r.wake_at ? ` · until ${formatIST(r.wake_at)}` : ""}` : r.note ?? "Reached the end"}</span></span>
                <StatusBadge {...(runTone[r.status] ?? { tone: "neutral" as Tone, label: r.status })} />
                <span className="tabular hidden w-28 text-right text-xs text-muted-foreground sm:block">{formatIST(r.updated_at)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <Dialog open={!!open} onOpenChange={(o) => { if (!o) setOpen(null); }}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader><DialogTitle>{open?.name ?? open?.phone}</DialogTitle><DialogDescription>Everything that happened to this person in the flow.</DialogDescription></DialogHeader>
          <ol className="max-h-96 space-y-3 overflow-y-auto pr-1">
            {(events.data?.events ?? []).map((e, i) => <li key={i} className="flex gap-3 text-sm"><span className="tabular w-24 shrink-0 text-xs text-muted-foreground">{formatIST(e.at)}</span><span className="break-words">{say(e)}</span></li>)}
            {events.isLoading ? <li className="text-sm text-muted-foreground">Loading…</li> : null}
          </ol>
        </DialogContent>
      </Dialog>
    </div>
  );
}
