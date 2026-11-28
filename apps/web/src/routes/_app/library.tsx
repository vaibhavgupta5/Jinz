import { useConfirm } from "@/components/app/confirm";
import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Library as LibraryIcon, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, q } from "@/lib/api";

export const Route = createFileRoute("/_app/library")({ component: LibraryPage });

function LibraryPage() {
  return (
    <>
      <PageHeader title="Library" description="Messages you reuse, so you never type them twice." />
      <Tabs defaultValue="templates">
        <TabsList>
          <TabsTrigger value="templates">Saved messages</TabsTrigger>
          <TabsTrigger value="quick">Quick replies</TabsTrigger>
        </TabsList>
        <TabsContent value="templates" className="pt-4">
          <Section path="templates" query={q.templates()} nameLabel="Name" namePlaceholder="Diwali offer" help="Use these when you create a campaign." />
        </TabsContent>
        <TabsContent value="quick" className="pt-4">
          <Section path="quick-replies" query={q.quick()} nameLabel="Shortcut" namePlaceholder="/thanks" help="In the inbox, type the shortcut to drop the reply in." />
        </TabsContent>
      </Tabs>
    </>
  );
}

function Section({ path, query, nameLabel, namePlaceholder, help }: { path: string; query: ReturnType<typeof q.templates>; nameLabel: string; namePlaceholder: string; help: string }) {
  const ask = useConfirm();
  const qc = useQueryClient();
  const list = useQuery(query);
  const [name, setName] = useState("");
  const [body, setBody] = useState("");
  const refresh = () => qc.invalidateQueries({ queryKey: query.queryKey });
  const add = useMutation({
    mutationFn: () => api(orgPath(`/${path}`), { method: "POST", body: { name, body } }),
    onSuccess: () => { setName(""); setBody(""); refresh(); toast.success("Saved"); },
    onError: (e) => toast.error((e as Error).message),
  });
  const del = useMutation({ mutationFn: (id: string) => api(orgPath(`/${path}/${id}`), { method: "DELETE" }), onSuccess: refresh });
  const items = list.data?.items ?? [];
  return (
    <div className="grid gap-6 lg:grid-cols-[1fr_22rem]">
      <div>
        {items.length === 0 && !list.isLoading ? (
          <EmptyState icon={LibraryIcon} title="Nothing saved yet" description={help} />
        ) : (
          <ul className="divide-y rounded-lg border bg-card">
            {items.map((i) => (
              <li key={i.id} className="flex items-start gap-3 px-4 py-3">
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium">{i.name}</p>
                  <p className="whitespace-pre-wrap break-words text-sm text-muted-foreground">{i.body}</p>
                </div>
                <Button variant="ghost" size="icon" aria-label={`Delete ${i.name}`} onClick={() => ask("Campaigns already using it keep their own copy.", { title: `Delete "${i.name}"?`, confirmLabel: "Delete" }).then((ok) => ok && del.mutate(i.id))}><Trash2 /></Button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <form className="h-fit space-y-4 rounded-lg border bg-card p-5" onSubmit={(e) => { e.preventDefault(); add.mutate(); }}>
        <h2 className="text-sm font-semibold">Add new</h2>
        <div className="space-y-2"><Label htmlFor={`${path}-n`}>{nameLabel}</Label><Input id={`${path}-n`} value={name} onChange={(e) => setName(e.target.value)} placeholder={namePlaceholder} /></div>
        <div className="space-y-2"><Label htmlFor={`${path}-b`}>Message</Label><Textarea id={`${path}-b`} rows={5} value={body} onChange={(e) => setBody(e.target.value)} /></div>
        <p className="text-sm text-muted-foreground">{help}</p>
        <Button type="submit" variant="brand" disabled={!name.trim() || !body.trim() || add.isPending}>Save</Button>
      </form>
    </div>
  );
}
