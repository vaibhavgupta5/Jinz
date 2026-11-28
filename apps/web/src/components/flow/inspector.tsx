import { Trash2 } from "lucide-react";
import { LibraryPicker } from "@/components/app/library-picker";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { isTrigger, meta, span, type FlowNode, type Kind, type StepData } from "@/lib/flows";

const units = [["minutes", 1], ["hours", 60], ["days", 1440]] as const;

function Duration({ value, onChange, label }: { value: number; onChange: (m: number) => void; label: string }) {
  const unit = value % 1440 === 0 && value > 0 ? 1440 : value % 60 === 0 && value > 0 ? 60 : 1;
  const amount = value / unit;
  return (
    <div className="space-y-2">
      <Label htmlFor="dur">{label}</Label>
      <div className="flex gap-2">
        <Input id="dur" type="number" min={1} value={Number.isFinite(amount) ? amount : ""} onChange={(e) => onChange(Math.max(1, Number(e.target.value) || 1) * unit)} className="w-24" />
        <select aria-label="Unit" value={unit} onChange={(e) => onChange(Math.max(1, amount) * Number(e.target.value))} className="h-10 rounded-md border bg-background px-2 text-sm text-foreground">
          {units.map(([u, n]) => <option key={u} value={n}>{u}</option>)}
        </select>
      </div>
      <p className="text-xs text-muted-foreground">That is {span(value || 0)}.</p>
    </div>
  );
}

export function Inspector({ node, onChange, onDelete, fieldKeys }: { node: FlowNode; onChange: (d: StepData) => void; onDelete: () => void; fieldKeys: string[] }) {
  const d = node.data;
  const kind = node.type as Kind;
  const m = meta[kind];
  const set = (patch: StepData) => onChange({ ...d, ...patch });
  const str = (k: string) => (typeof d[k] === "string" ? (d[k] as string) : "");
  return (
    <div className="space-y-5">
      <div>
        <h2 className="text-sm font-semibold">{m.title}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{m.help}</p>
      </div>

      {node.type === "trigger_keyword" ? (
        <div className="space-y-2"><Label htmlFor="words">Words to listen for</Label><Input id="words" value={((d.words as string[]) ?? []).join(", ")} onChange={(e) => set({ words: e.target.value.split(",").map((w) => w.trim()) })} placeholder="price, rate, cost" /><p className="text-xs text-muted-foreground">Separate with commas. Capital letters do not matter.</p><Label htmlFor="match">Match</Label><select id="match" className="h-10 w-full rounded-md border bg-background px-3 text-sm" value={(d.match as string) === "exact" ? "exact" : "contains"} onChange={(e) => set({ match: e.target.value })}><option value="exact">Message is exactly the word</option><option value="contains">Message contains the word</option></select></div>
      ) : null}
      {node.type === "trigger_tag" || node.type === "tag" ? (
        <div className="space-y-2"><Label htmlFor="tg">Tag</Label><Input id="tg" value={str("tag")} onChange={(e) => set({ tag: e.target.value })} placeholder="asked-price" /></div>
      ) : null}
      {node.type === "tag" ? (
        <label className="flex items-center gap-2 text-sm"><Checkbox checked={d.remove === true} onCheckedChange={(v) => set({ remove: v === true })} /> Remove the tag instead of adding it</label>
      ) : null}
      {node.type === "trigger_time" ? (
        <>
          <div className="space-y-2"><Label htmlFor="at">Start at</Label><Input id="at" type="datetime-local" value={str("at") ? str("at").slice(0, 16) : ""} onChange={(e) => set({ at: e.target.value ? new Date(e.target.value).toISOString() : "" })} /><p className="text-xs text-muted-foreground">In your browser's time. It runs once.</p></div>
          <div className="space-y-2"><Label htmlFor="ttag">Only people with this tag (optional)</Label><Input id="ttag" value={str("tag")} onChange={(e) => set({ tag: e.target.value })} placeholder="Leave empty for everyone" /></div>
        </>
      ) : null}
      {node.type === "send" ? (
        <div className="space-y-3">
          <div className="flex flex-wrap gap-2"><LibraryPicker onPick={(body) => set({ body, template_id: undefined })} /></div>
          <div className="space-y-2"><Label htmlFor="body">Message</Label><Textarea id="body" rows={7} value={str("body")} onChange={(e) => set({ body: e.target.value })} placeholder="Write your message…" /></div>
          <div className="flex flex-wrap gap-2">
            {[["{name:there}", "Their name"], ...fieldKeys.map((k) => [`{${k}}`, k]), ["{Hi|Hello}", "Vary wording"]].map(([v, label]) => <Button key={v} type="button" size="sm" variant="secondary" onClick={() => set({ body: `${str("body")}${str("body") && !str("body").endsWith(" ") ? " " : ""}${v}` })} title={v}>{label}</Button>)}
          </div>
          <p className="text-xs text-muted-foreground">Flow messages go out a little apart from each other, so a long list never sends in a burst.</p>
        </div>
      ) : null}
      {node.type === "wait" ? <Duration label="Wait for" value={Number(d.minutes) || 0} onChange={(minutes) => set({ minutes })} /> : null}
      {node.type === "wait_reply" ? (
        <>
          <Duration label="Wait up to" value={Number(d.minutes) || 0} onChange={(minutes) => set({ minutes })} />
          <p className="text-xs text-muted-foreground">If they reply, they follow the “Replied” line right away. If not, they follow “No reply” when time is up.</p>
        </>
      ) : null}
      {node.type === "condition" ? (
        <>
          <div className="space-y-2"><Label htmlFor="ck">Check whether</Label>
            <select id="ck" value={str("kind") || "replied"} onChange={(e) => set({ kind: e.target.value })} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground">
              <option value="replied">They have replied since the flow started</option><option value="has_tag">They have a tag</option><option value="field">A detail has a value</option>
            </select></div>
          {d.kind === "has_tag" ? <div className="space-y-2"><Label htmlFor="ctag">Tag</Label><Input id="ctag" value={str("tag")} onChange={(e) => set({ tag: e.target.value })} /></div> : null}
          {d.kind === "field" ? (
            <div className="grid gap-4"><div className="space-y-2"><Label htmlFor="cf">Detail</Label><Input id="cf" list="field-keys" value={str("field")} onChange={(e) => set({ field: e.target.value })} placeholder="city" /><datalist id="field-keys">{fieldKeys.map((k) => <option key={k} value={k} />)}</datalist></div><div className="space-y-2"><Label htmlFor="ce">Is</Label><Input id="ce" value={str("equals")} onChange={(e) => set({ equals: e.target.value })} placeholder="Pune" /></div></div>
          ) : null}
        </>
      ) : null}
      {node.type === "split" ? (
        <div className="space-y-2"><Label htmlFor="pc">Group A gets</Label>
          <div className="flex items-center gap-3"><input id="pc" type="range" min={1} max={99} value={Number(d.percent) || 50} onChange={(e) => set({ percent: Number(e.target.value) })} className="flex-1 accent-[var(--brand)]" /><span className="tabular w-12 text-right text-sm font-medium">{Number(d.percent) || 50}%</span></div>
          <p className="text-xs text-muted-foreground">Everyone else goes to group B. Each person always lands in the same group.</p></div>
      ) : null}

      {!isTrigger(kind) ? (
        <div className="border-t pt-4"><Button type="button" variant="ghost" size="sm" className="text-destructive hover:text-destructive" onClick={onDelete}><Trash2 /> Delete this step</Button></div>
      ) : null}
    </div>
  );
}
