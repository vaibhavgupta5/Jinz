import { useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ArrowDown, Plus, X } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath } from "@/lib/api";

type Step = { type: "send"; body: string } | { type: "wait"; minutes: number } | { type: "tag"; tag: string };

export type AutomationInit = { id?: string; name: string; kind: "keyword" | "new_contact"; words: string; match?: "exact" | "contains"; steps: Step[]; on?: boolean };

export function AutomationForm({ init }: { init?: AutomationInit }) {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const editing = !!init?.id;
  const [name, setName] = useState(init?.name ?? "");
  const [kind, setKind] = useState<"keyword" | "new_contact">(init?.kind ?? "keyword");
  const [match, setMatch] = useState<"exact" | "contains">(init?.match ?? "exact");
  const [words, setWords] = useState(init?.words ?? "price, rate");
  const [steps, setSteps] = useState<Step[]>(init?.steps ?? [{ type: "send", body: "Hi {name:there}, thanks for writing! " }]);

  const payload = { name, trigger: kind === "keyword" ? { type: "keyword", match, words: words.split(",").map((w) => w.trim()).filter(Boolean) } : { type: "new_contact" }, steps };
  const save = useMutation({
    mutationFn: async (on: boolean | null) => {
      if (editing) {
        await api(orgPath(`/automations/${init!.id}`), { method: "PUT", body: payload });
        return null;
      }
      const r = await api<{ id: string }>(orgPath("/automations"), { method: "POST", body: payload });
      if (on) await api(orgPath(`/automations/${r.id}`), { method: "PATCH", body: { status: "on" } });
      return on;
    },
    onSuccess: async (on) => {
      await qc.invalidateQueries({ queryKey: ["automations"] });
      toast.success(editing ? "Changes saved" : on ? "Automation is on" : "Saved, currently off");
      navigate({ to: "/automations" });
    },
    onError: (e) => toast.error((e as Error).message),
  });
  const update = (i: number, s: Step) => setSteps(steps.map((x, j) => (j === i ? s : x)));

  return (
    <div className="mx-auto max-w-2xl">
      <PageHeader title={editing ? "Edit automation" : "New automation"} description={editing ? "Changes apply to the next person who triggers it." : "Say when it starts, then what we should do."} />
      <div className="space-y-6">
        <div className="space-y-2">
          <Label htmlFor="aname">Name</Label>
          <Input id="aname" value={name} onChange={(e) => setName(e.target.value)} placeholder="Price reply" />
        </div>

        <section className="space-y-4 rounded-lg border bg-card p-5" aria-label="When">
          <h2 className="text-sm font-semibold">When this happens</h2>
          <div className="flex gap-2">
            {([["keyword", "Someone writes a word"], ["new_contact", "A new person messages"]] as const).map(([k, label]) => (
              <Button key={k} type="button" size="sm" variant={kind === k ? "default" : "outline"} onClick={() => setKind(k)}>{label}</Button>
            ))}
          </div>
          {kind === "keyword" ? (
            <div className="space-y-2">
              <Label htmlFor="words">Words to listen for</Label>
              <Input id="words" value={words} onChange={(e) => setWords(e.target.value)} />
              <p className="text-sm text-muted-foreground">Separate with commas. Capital letters do not matter.</p>
              <div className="flex gap-2 pt-1" role="group" aria-label="How to match">
                {([["exact", "Message is exactly the word"], ["contains", "Message contains the word"]] as const).map(([k, label]) => (
                  <Button key={k} type="button" size="sm" variant={match === k ? "default" : "outline"} onClick={() => setMatch(k)}>{label}</Button>
                ))}
              </div>
              <p className="text-sm text-muted-foreground">{match === "exact" ? "“hi” replies to “hi” only, not “hi there”." : "“hi” replies to “hi there”, but never to “helohi” or “this”."}</p>
            </div>
          ) : null}
        </section>

        <ol className="space-y-2" aria-label="Steps">
          {steps.map((s, i) => (
            <li key={i}>
              {i > 0 ? <ArrowDown className="mx-auto mb-2 size-4 text-muted-foreground" aria-hidden /> : null}
              <div className="space-y-2 rounded-lg border bg-card p-4">
                <div className="flex items-center justify-between">
                  <h3 className="text-sm font-semibold">{s.type === "send" ? "Send a message" : s.type === "wait" ? "Wait" : "Add a tag"}</h3>
                  {steps.length > 1 ? <Button type="button" variant="ghost" size="icon" aria-label="Remove step" onClick={() => setSteps(steps.filter((_, j) => j !== i))}><X /></Button> : null}
                </div>
                {s.type === "send" ? <Textarea rows={3} aria-label="Message" value={s.body} onChange={(e) => update(i, { type: "send", body: e.target.value })} /> : null}
                {s.type === "wait" ? (
                  <div className="flex items-center gap-2 text-sm">
                    <Input type="number" min={1} className="w-24" aria-label="Minutes" value={s.minutes} onChange={(e) => update(i, { type: "wait", minutes: Number(e.target.value) })} />
                    minutes <span className="text-muted-foreground">(1440 = one day)</span>
                  </div>
                ) : null}
                {s.type === "tag" ? <Input aria-label="Tag" value={s.tag} onChange={(e) => update(i, { type: "tag", tag: e.target.value })} placeholder="asked-price" /> : null}
              </div>
            </li>
          ))}
        </ol>
        <div className="flex flex-wrap gap-2">
          <Button type="button" size="sm" variant="outline" onClick={() => setSteps([...steps, { type: "send", body: "" }])}><Plus /> Message</Button>
          <Button type="button" size="sm" variant="outline" onClick={() => setSteps([...steps, { type: "wait", minutes: 60 }])}><Plus /> Wait</Button>
          <Button type="button" size="sm" variant="outline" onClick={() => setSteps([...steps, { type: "tag", tag: "" }])}><Plus /> Tag</Button>
        </div>
        <p className="text-sm text-muted-foreground">People who write STOP are never messaged again, even in the middle of an automation.</p>
        <div className="flex justify-end gap-2 border-t pt-5">
          <Button variant="ghost" onClick={() => navigate({ to: "/automations" })}>Cancel</Button>
          {editing ? (
            <Button variant="brand" disabled={save.isPending || !name.trim()} onClick={() => save.mutate(null)}>Save changes</Button>
          ) : (
            <>
              <Button variant="outline" disabled={save.isPending} onClick={() => save.mutate(false)}>Save, keep off</Button>
              <Button variant="brand" disabled={save.isPending || !name.trim()} onClick={() => save.mutate(true)}>Save and turn on</Button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
