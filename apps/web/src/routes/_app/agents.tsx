import { useConfirm } from "@/components/app/confirm";
import { useState } from "react";
import { Link, createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Bot, Plus, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, type Agent } from "@/lib/api";

export const Route = createFileRoute("/_app/agents")({ component: AgentsPage });

type Template = { id: string; name: string; language: Agent["language"]; greeting: string; instructions: string };
const empty = { name: "", language: "hinglish" as Agent["language"], greeting: "", instructions: "", knowledge: "", provider: "gemini" };
const providerName: Record<string, string> = { gemini: "Google Gemini", openai: "OpenAI", anthropic: "Anthropic Claude" };

function AgentsPage() {
  const ask = useConfirm();
  const qc = useQueryClient();
  const agents = useQuery({ queryKey: ["agents"], queryFn: () => api<{ agents: Agent[] }>(orgPath("/agents")) });
  const templates = useQuery({ queryKey: ["agent-templates"], queryFn: () => api<{ templates: Template[] }>("/agent-templates"), staleTime: Infinity });
  const [form, setForm] = useState<(typeof empty & { id?: string }) | null>(null);
  const refresh = () => qc.invalidateQueries({ queryKey: ["agents"] });
  const save = useMutation({
    mutationFn: (f: typeof empty & { id?: string }) => api(orgPath(f.id ? `/agents/${f.id}` : "/agents"), { method: f.id ? "PUT" : "POST", body: f }),
    onSuccess: () => { setForm(null); refresh(); toast.success("Agent saved"); },
    onError: (e) => toast.error((e as Error).message),
  });
  const del = useMutation({ mutationFn: (id: string) => api(orgPath(`/agents/${id}`), { method: "DELETE" }), onSuccess: refresh });
  const rows = agents.data?.agents ?? [];
  const set = (patch: Partial<typeof empty>) => setForm((f) => (f ? { ...f, ...patch } : f));

  if (form) {
    return (
      <div className="mx-auto max-w-2xl">
        <PageHeader title={form.id ? "Edit agent" : "New agent"} description="Tell the agent who it is, what to say first and how to behave." />
        {!form.id ? (
          <div className="mb-5 space-y-2">
            <Label>Start from a ready-made agent</Label>
            <div className="flex flex-wrap gap-1.5">
              {templates.data?.templates.map((t) => (
                <Button key={t.id} type="button" size="sm" variant="outline" onClick={() => setForm({ ...form, name: form.name || t.name, language: t.language, greeting: t.greeting, instructions: t.instructions })}>{t.name}</Button>
              ))}
            </div>
          </div>
        ) : null}
        <form className="space-y-6" onSubmit={(e) => { e.preventDefault(); save.mutate(form); }}>
          <div className="space-y-2"><Label htmlFor="an">Name</Label><Input id="an" value={form.name} onChange={(e) => set({ name: e.target.value })} placeholder="Lead qualifier" /></div>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2"><Label htmlFor="al">Language</Label>
              <select id="al" value={form.language} onChange={(e) => set({ language: e.target.value as Agent["language"] })} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground">
                <option value="hinglish">Hinglish</option><option value="hi">Hindi</option><option value="en">English</option>
              </select></div>
            <div className="space-y-2"><Label htmlFor="ap">AI to use</Label>
              <select id="ap" value={form.provider} onChange={(e) => set({ provider: e.target.value })} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground">
                {Object.entries(providerName).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
              </select></div>
          </div>
          <div className="space-y-2"><Label htmlFor="ag">What it says first</Label><Textarea id="ag" rows={2} value={form.greeting} onChange={(e) => set({ greeting: e.target.value })} /><p className="text-sm text-muted-foreground">Use {"{name:ji}"} to say their name.</p></div>
          <div className="space-y-2"><Label htmlFor="ai">How it should behave</Label><Textarea id="ai" rows={6} value={form.instructions} onChange={(e) => set({ instructions: e.target.value })} /></div>
          <div className="space-y-2"><Label htmlFor="ak">What it should know (optional)</Label><Textarea id="ak" rows={4} value={form.knowledge} onChange={(e) => set({ knowledge: e.target.value })} placeholder="Prices, timings, address, common questions…" /></div>
          <div className="flex justify-end gap-2 border-t pt-4">
            <Button type="button" variant="ghost" onClick={() => setForm(null)}>Cancel</Button>
            <Button type="submit" variant="brand" disabled={save.isPending}>Save agent</Button>
          </div>
        </form>
      </div>
    );
  }

  return (
    <>
      <PageHeader title="AI agents" description="Agents that can talk to your leads on phone calls, in Hindi, English or Hinglish." actions={<Button variant="brand" onClick={() => setForm({ ...empty })}><Plus /> New agent</Button>} />
      <p className="mb-4 rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground" role="note">Agents are saved and ready, but calling is not connected yet, so they cannot make or take calls today.</p>
      {rows.length === 0 && !agents.isLoading ? (
        <EmptyState icon={Bot} title="No agents yet" description="Start from a ready-made agent like “Lead qualifier” and change the words to fit your business." action={<Button variant="brand" onClick={() => setForm({ ...empty })}>Create an agent</Button>} />
      ) : (
        <ul className="divide-y rounded-lg border bg-card">
          {rows.map((a) => (
            <li key={a.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{a.name}</p>
                <p className="truncate text-sm text-muted-foreground">{providerName[a.provider] ?? a.provider} · {a.language === "hi" ? "Hindi" : a.language === "en" ? "English" : "Hinglish"}</p>
              </div>
              {a.has_key ? <StatusBadge tone="success" label="AI key added" /> : <Link to="/settings" className="text-sm underline underline-offset-4"><StatusBadge tone="warning" label="Needs an AI key" /></Link>}
              <Button size="sm" variant="outline" onClick={() => setForm({ id: a.id, name: a.name, language: a.language, greeting: a.greeting, instructions: a.instructions, knowledge: a.knowledge, provider: a.provider })}>Edit</Button>
              <Button size="icon" variant="ghost" aria-label={`Delete ${a.name}`} onClick={() => ask("Its settings will be lost.", { title: `Delete "${a.name}"?`, confirmLabel: "Delete" }).then((ok) => ok && del.mutate(a.id))}><Trash2 /></Button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
