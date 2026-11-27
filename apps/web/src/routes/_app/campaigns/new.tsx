import { useEffect, useMemo, useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Plus, TriangleAlert, X } from "lucide-react";
import { toast } from "sonner";
import { PacingTimeline } from "@/components/app/pacing-timeline";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, q, type CampaignDetail, type Contact } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";
import { duration, plan, presetInfo, presets, riskOf, type Pacing } from "@/lib/pacing";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/campaigns/new")({
  validateSearch: (s: Record<string, unknown>): { edit?: string } => (typeof s.edit === "string" ? { edit: s.edit } : {}),
  component: NewCampaign,
});

const steps = ["Who", "Message", "Numbers and speed", "When and retries", "Review"] as const;
const SAMPLE: Record<string, string> = { name: "Asha", city: "Pune" };
const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** Same rules as the server: {name:friend} fills a variable, {Hi|Hello} picks one option. */
function preview(body: string, nameMissing: boolean, fallback: string): string {
  return body.replace(/\{([^}]*)\}/g, (_, inner: string) => {
    if (inner.includes("|")) return inner.split("|")[0];
    const [key, own = ""] = inner.split(":");
    const k = key.trim();
    if (k === "name" && nameMissing) return own || fallback;
    return SAMPLE[k] ?? own;
  });
}

type Variant = { key: string; body: string };

function NewCampaign() {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const { edit } = Route.useSearch();
  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [tag, setTag] = useState<string | null>(null);
  const [variants, setVariants] = useState<Variant[]>([{ key: "A", body: "Hi {name:there}, " }]);
  const [abOn, setAbOn] = useState(false);
  const [abMode, setAbMode] = useState<"split" | "test">("test");
  const [abPercent, setAbPercent] = useState(20);
  const [active, setActive] = useState("A");
  const [nameFallback, setNameFallback] = useState("there");
  const [accountIds, setAccountIds] = useState<string[]>([]);
  const [distribution, setDistribution] = useState<"even" | "fill" | "sticky">("even");
  const [pacing, setPacing] = useState<Pacing>(presets.safe);
  const [understand, setUnderstand] = useState(false);
  const [startLater, setStartLater] = useState(false);
  const [startAt, setStartAt] = useState("");
  const [windowOn, setWindowOn] = useState(false);
  const [win, setWin] = useState({ days: [1, 2, 3, 4, 5, 6, 7], from: "10:00", to: "20:00" });
  const [retryMode, setRetryMode] = useState<"auto" | "manual">("auto");
  const [specific, setSpecific] = useState<number | null>(null);

  const contacts = useQuery({ queryKey: ["contacts", "all"], queryFn: () => api<{ contacts: Contact[] }>(orgPath("/contacts?limit=200")) });
  const accounts = useQuery(q.accounts());
  const credits = useQuery(q.credits());
  const templates = useQuery(q.templates());
  const existing = useQuery({ queryKey: ["campaign", edit], queryFn: () => api<CampaignDetail>(orgPath(`/campaigns/${edit}`)), enabled: !!edit, staleTime: 0 });

  // Editing a draft: fill the form from it once.
  const [loaded, setLoaded] = useState(false);
  useEffect(() => {
    const c = existing.data?.campaign;
    if (!c || loaded) return;
    setLoaded(true);
    setName(c.name);
    setTag(c.tag);
    setNameFallback(c.name_fallback ?? "there");
    setDistribution((c.distribution as "even") ?? "even");
    setAccountIds(c.numbers.map((n) => n.id));
    setPacing({ ...presets.safe, ...(c.pacing as Pacing) });
    setRetryMode(c.retry.mode === "manual" ? "manual" : "auto");
    setSpecific(c.specific_audience ?? null);
    const vs = (c.variants as Variant[] | null) ?? [];
    if (vs.length > 1) { setAbOn(true); setVariants(vs); setActive(vs[0].key); setAbMode(c.ab?.mode === "split" ? "split" : "test"); setAbPercent(c.ab?.test_percent ?? 20); }
    else setVariants([{ key: "A", body: c.body }]);
    if (c.schedule?.start_at) { setStartLater(true); setStartAt(c.schedule.start_at.slice(0, 16)); }
    const w = c.schedule?.window;
    if (w && (w.from !== "00:00" || w.to !== "24:00" || w.days?.length !== 7)) { setWindowOn(true); setWin({ days: w.days, from: w.from, to: w.to }); }
  }, [existing.data, loaded]);

  const tags = useMemo(() => {
    const m = new Map<string, number>();
    for (const c of contacts.data?.contacts ?? []) for (const t of c.tags) m.set(t, (m.get(t) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [contacts.data]);
  const all = (contacts.data?.contacts ?? []).filter((c) => c.wa_consent !== "opted_out");
  const audience = specific !== null ? { length: specific, noName: 0 } : (() => { const l = tag ? all.filter((c) => c.tags.includes(tag)) : all; return { length: l.length, noName: l.filter((c) => !c.name?.trim()).length }; })();
  const connected = (accounts.data?.accounts ?? []).filter((a) => a.status === "connected");
  const chosen = connected.filter((a) => accountIds.includes(a.id));
  const perMessage = 10;
  const cost = audience.length * perMessage;
  const short = credits.data ? cost > credits.data.available_paise : false;
  const risk = riskOf(pacing);
  const body = variants.find((v) => v.key === active)?.body ?? variants[0].body;
  const usesName = variants.some((v) => v.body.includes("{name}"));
  const startsIso = startLater && startAt ? new Date(startAt).toISOString() : null;
  const finish = plan(pacing, audience.length).totalSecs;

  const payload = {
    name, tag, body: variants[0].body, wa_account_ids: chosen.map((a) => a.id), distribution, pacing,
    retry: { mode: retryMode }, name_fallback: nameFallback,
    variants: abOn ? variants : [], ab: abOn ? { mode: abMode, test_percent: abPercent } : { mode: "split" },
    schedule: { ...(startsIso ? { start_at: startsIso } : {}), ...(windowOn ? { window: win } : {}) },
  };
  const save = useMutation({
    mutationFn: async (start: boolean) => {
      const id = edit ?? (await api<{ id: string }>(orgPath("/campaigns"), { method: "POST", body: payload })).id;
      if (edit) await api(orgPath(`/campaigns/${edit}`), { method: "PUT", body: payload });
      if (start) await api(orgPath(`/campaigns/${id}/launch`), { method: "POST" });
      return start;
    },
    onSettled: () => Promise.all([qc.invalidateQueries({ queryKey: ["campaigns"] }), qc.invalidateQueries({ queryKey: ["credits"] }), qc.invalidateQueries({ queryKey: ["campaign", edit] })]),
    onSuccess: (started) => { toast.success(started ? (startsIso ? "Campaign scheduled" : "Campaign started") : "Saved as draft"); navigate({ to: "/campaigns" }); },
    onError: (e) => toast.error((e as Error).message),
  });

  const needsAck = risk !== "safe";
  const paceOk = !needsAck || understand;
  const canNext = [
    (audience.length > 0 || specific !== null) && name.trim().length > 0,
    variants.every((v) => v.body.trim().length > 0),
    chosen.length > 0 && paceOk,
    !startLater || startAt !== "",
    chosen.length > 0 && !short,
  ][step];

  const setPreset = (p: Pacing["preset"]) => { setPacing(presets[p]); setUnderstand(false); };
  const patch = (x: Partial<Pacing>) => { setPacing({ ...pacing, preset: "custom", ...x }); setUnderstand(false); };
  const updateVariant = (key: string, text: string) => setVariants(variants.map((v) => (v.key === key ? { ...v, body: text } : v)));
  const addVariant = () => { const k = "ABC"[variants.length]; if (k) { setVariants([...variants, { key: k, body: variants[0].body }]); setActive(k); } };
  const removeVariant = (k: string) => { const next = variants.filter((v) => v.key !== k); setVariants(next); setActive(next[0].key); if (next.length < 2) setAbOn(false); };

  return (
    <div className="mx-auto max-w-3xl">
      <PageHeader title={edit ? "Edit campaign" : "New campaign"} description="Nothing is sent until you press Start." />
      <ol className="mb-8 grid grid-cols-5 gap-2" aria-label="Steps">
        {steps.map((s, i) => (
          <li key={s} aria-current={i === step ? "step" : undefined} className={cn("flex items-center gap-2 border-b-2 pb-2 text-sm", i === step ? "border-brand font-medium" : "border-border text-muted-foreground")}>
            <span className={cn("flex size-5 shrink-0 items-center justify-center rounded-full border text-xs", i < step && "border-brand bg-brand text-brand-foreground")}>{i < step ? <Check className="size-3" /> : i + 1}</span>
            <span className="hidden truncate sm:inline">{s}</span>
          </li>
        ))}
      </ol>

      {step === 0 ? (
        <section className="space-y-6" aria-label="Who">
          <div className="space-y-2">
            <Label htmlFor="cname">Campaign name</Label>
            <Input id="cname" value={name} onChange={(e) => setName(e.target.value)} placeholder="Diwali offer" />
            <p className="text-sm text-muted-foreground">Only you see this.</p>
          </div>
          {specific !== null ? (
            <p className="rounded-lg border bg-muted/40 px-4 py-3 text-sm">This campaign goes to a specific list of <strong className="tabular font-medium">{specific}</strong> people, chosen when it was copied.</p>
          ) : (
            <fieldset className="space-y-2">
              <legend className="mb-2 text-sm font-medium">Send to</legend>
              {[{ id: null, label: "Everyone", n: all.length }, ...tags.map(([t, n]) => ({ id: t, label: t, n }))].map((o) => (
                <label key={o.id ?? "all"} className={cn("flex cursor-pointer items-center gap-3 rounded-md border p-3 text-sm transition-colors hover:bg-accent/50", tag === o.id && "border-brand bg-accent")}>
                  <input type="radio" name="aud" checked={tag === o.id} onChange={() => setTag(o.id)} className="accent-[var(--brand)]" />
                  <span className="flex-1">{o.label}</span>
                  <span className="tabular text-muted-foreground">{formatNumber(o.n)} people</span>
                </label>
              ))}
              {all.length === 0 ? <p className="text-sm text-muted-foreground">You have no contacts yet. <Link to="/contacts" className="underline underline-offset-4">Add some first.</Link></p> : null}
              <p className="pt-1 text-sm text-muted-foreground">People who asked to stop are left out automatically.</p>
            </fieldset>
          )}
        </section>
      ) : null}

      {step === 1 ? (
        <section className="space-y-6" aria-label="Message">
          <div className="grid gap-6 md:grid-cols-2">
            <div className="space-y-5">
              {abOn ? (
                <div role="tablist" aria-label="Message versions" className="flex flex-wrap items-center gap-1">
                  {variants.map((v) => (
                    <button key={v.key} role="tab" type="button" aria-selected={active === v.key} onClick={() => setActive(v.key)} className={cn("rounded-md border px-3 py-1 text-sm transition-colors", active === v.key ? "border-brand bg-accent font-medium" : "text-muted-foreground hover:text-foreground")}>Version {v.key}</button>
                  ))}
                  {variants.length < 3 ? <Button type="button" size="sm" variant="ghost" onClick={addVariant}><Plus /> Add</Button> : null}
                </div>
              ) : null}
              {(templates.data?.items.length ?? 0) > 0 ? (
                <div className="space-y-2">
                  <Label>Start from a saved message</Label>
                  <div className="flex flex-wrap gap-2">{templates.data?.items.map((t) => <Button key={t.id} type="button" size="sm" variant="outline" onClick={() => updateVariant(active, t.body)}>{t.name}</Button>)}</div>
                </div>
              ) : null}
              <div className="space-y-2">
                <div className="flex items-center justify-between"><Label htmlFor="body">{abOn ? `Message, version ${active}` : "Message"}</Label>{abOn && variants.length > 2 ? <button type="button" onClick={() => removeVariant(active)} className="inline-flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground"><X className="size-3" /> Remove version</button> : null}</div>
                <Textarea id="body" rows={8} value={body} onChange={(e) => updateVariant(active, e.target.value)} />
              </div>
              <div className="flex flex-wrap gap-2">
                {["{name:there}", "{city}", "{Hi|Hello|Namaste}"].map((v) => <Button key={v} type="button" size="sm" variant="secondary" onClick={() => updateVariant(active, body + v)}>{v}</Button>)}
              </div>
              <p className="text-sm text-muted-foreground">Use {"{name:there}"} for their name (or "there"). Wording like {"{Hi|Hello}"} varies the message so it does not look copied.</p>
            </div>
            <div className="space-y-5">
              <div>
                <p className="mb-2 text-sm font-medium">What people will see</p>
                <div className="space-y-3 rounded-lg bg-muted/60 p-4">
                  {[false, true].map((missing) => (
                    <div key={String(missing)}>
                      <p className="mb-1 text-xs text-muted-foreground">{missing ? "Someone with no name" : "Asha, who has a name"}</p>
                      <div className="ml-auto w-fit max-w-full rounded-lg bg-brand/15 px-3 py-2 text-sm"><p className="whitespace-pre-wrap break-words">{preview(body, missing, nameFallback) || "Your message appears here."}</p></div>
                    </div>
                  ))}
                </div>
              </div>
              {usesName ? (
                <div className="space-y-2">
                  <Label htmlFor="fb">If someone has no name, say</Label>
                  <Input id="fb" value={nameFallback} onChange={(e) => setNameFallback(e.target.value)} placeholder="there" />
                  <p className={cn("text-sm", audience.noName > 0 ? "text-foreground" : "text-muted-foreground")}>{audience.noName > 0 ? `${audience.noName} of ${audience.length} people have no name. They will see “${nameFallback || "…"}”.` : "Everyone in this list has a name."}</p>
                </div>
              ) : null}
            </div>
          </div>
          <div className="rounded-lg border p-4">
            <label className="flex items-start gap-3 text-sm">
              <Checkbox checked={abOn} onCheckedChange={(v) => { const on = v === true; setAbOn(on); if (on && variants.length < 2) { setVariants([...variants, { key: "B", body: variants[0].body }]); } }} className="mt-0.5" />
              <span><span className="font-medium">Test two versions of this message (A/B)</span><span className="block text-muted-foreground">See which one gets more replies. You choose the winner.</span></span>
            </label>
            {abOn ? (
              <div className="mt-4 space-y-3 border-t pt-4">
                {[["test", "Test first, then I pick the winner", "A small group gets the versions now. When you have seen the replies, you pick one and the rest of the list gets it."], ["split", "Split everyone evenly", "Everyone gets one version, split evenly. Compare the replies afterwards."]].map(([m, t, d]) => (
                  <label key={m} className={cn("flex cursor-pointer items-start gap-3 rounded-md border p-3 text-sm", abMode === m && "border-brand bg-accent")}>
                    <input type="radio" name="abm" checked={abMode === m} onChange={() => setAbMode(m as "test" | "split")} className="mt-1 accent-[var(--brand)]" />
                    <span><span className="font-medium">{t}</span><span className="block text-muted-foreground">{d}</span></span>
                  </label>
                ))}
                {abMode === "test" ? (
                  <div className="flex items-center gap-2 text-sm"><Label htmlFor="pct">Test group</Label>
                    <select id="pct" value={abPercent} onChange={(e) => setAbPercent(Number(e.target.value))} className="h-10 rounded-md border bg-background px-2 text-foreground">{[10, 20, 30, 50].map((p) => <option key={p} value={p}>{p}% of the list (about {Math.ceil(audience.length * p / 100)} people)</option>)}</select>
                  </div>
                ) : null}
                {audience.length < 1000 ? <p className="text-sm text-muted-foreground">With fewer than about 500 people per version, a difference may be luck. Treat the result as a hint, not proof.</p> : null}
              </div>
            ) : null}
          </div>
        </section>
      ) : null}

      {step === 2 ? (
        <section className="space-y-8" aria-label="Numbers and speed">
          <fieldset className="space-y-3">
            <legend className="mb-1 text-sm font-medium">Send from</legend>
            {connected.length === 0 ? <p className="text-sm text-destructive" role="alert">You have no connected WhatsApp number. <Link to="/settings" className="underline underline-offset-4">Connect one in Settings.</Link></p> : null}
            {connected.map((a) => (
              <label key={a.id} className={cn("flex cursor-pointer items-center gap-3 rounded-md border p-3 text-sm transition-colors hover:bg-accent/50", accountIds.includes(a.id) && "border-brand bg-accent")}>
                <Checkbox checked={accountIds.includes(a.id)} onCheckedChange={(v) => setAccountIds(v === true ? [...accountIds, a.id] : accountIds.filter((x) => x !== a.id))} />
                <span className="min-w-0 flex-1"><span className="block font-medium">{a.display_name ?? "WhatsApp"}</span><span className="tabular block text-muted-foreground">{a.phone_e164}</span></span>
                <span className="text-right text-xs text-muted-foreground"><span className="tabular block">Up to {a.daily_cap} a day</span><span className="block">Health {a.health_score}%</span></span>
              </label>
            ))}
            {chosen.length > 1 ? (
              <div className="space-y-2 pt-2">
                <p className="text-sm font-medium">How to share the messages</p>
                <div role="radiogroup" className="grid gap-2 sm:grid-cols-3">
                  {([["even", "Spread evenly", "Recommended"], ["fill", "Fill one first", "Use the first number up, then the next"], ["sticky", "Usual number", "Keep each person with the number they already chat with"]] as const).map(([v, t, d]) => (
                    <label key={v} className={cn("cursor-pointer rounded-md border p-3 text-sm", distribution === v && "border-brand bg-accent")}>
                      <input type="radio" name="dist" className="sr-only" checked={distribution === v} onChange={() => setDistribution(v)} />
                      <span className="block font-medium">{t}</span><span className="block text-muted-foreground">{d}</span>
                    </label>
                  ))}
                </div>
                <p className="flex gap-2 rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground"><TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden /><span>More numbers means less load on each one. It does not make it safe to message people who did not agree to hear from you, because they can still report the message.</span></p>
              </div>
            ) : null}
          </fieldset>

          <fieldset className="space-y-3">
            <legend className="mb-1 text-sm font-medium">How fast</legend>
            <div role="radiogroup" className="grid gap-2 sm:grid-cols-2">
              {(Object.keys(presetInfo) as Pacing["preset"][]).map((k) => (
                <label key={k} className={cn("cursor-pointer rounded-md border p-3 text-sm transition-colors hover:bg-accent/50", pacing.preset === k && "border-brand bg-accent")}>
                  <input type="radio" name="pace" className="sr-only" checked={pacing.preset === k} onChange={() => setPreset(k)} />
                  <span className="flex items-center justify-between gap-2"><span className="font-medium">{presetInfo[k].title}</span>{presetInfo[k].tag ? <StatusBadge tone="success" label={presetInfo[k].tag!} /> : null}</span>
                  <span className="mt-1 block text-muted-foreground">{presetInfo[k].line}</span>
                </label>
              ))}
            </div>
            {pacing.preset === "batches" || pacing.preset === "custom" ? (
              <div className="grid gap-4 rounded-lg border p-4 sm:grid-cols-2">
                <Num id="bs" label="Messages in a batch" value={pacing.batch_size ?? ""} placeholder="No batches" min={1} onChange={(v) => patch({ batch_size: v })} />
                <Num id="bg" label="Wait between batches (minutes)" value={pacing.batch_gap_min} min={0} onChange={(v) => patch({ batch_gap_min: v ?? 0 })} />
                {pacing.preset === "custom" ? (
                  <>
                    <Num id="lo" label="Shortest gap between messages (seconds)" value={pacing.per_message_secs[0]} min={3} onChange={(v) => patch({ per_message_secs: [Math.max(3, v ?? 3), Math.max(pacing.per_message_secs[1], v ?? 3)] })} />
                    <Num id="hi" label="Longest gap (seconds)" value={pacing.per_message_secs[1]} min={3} onChange={(v) => patch({ per_message_secs: [pacing.per_message_secs[0], Math.max(v ?? 3, pacing.per_message_secs[0])] })} />
                    <Num id="re" label="Short rest every (messages)" value={pacing.rest_every ?? ""} placeholder="No rests" min={1} onChange={(v) => patch({ rest_every: v })} />
                  </>
                ) : null}
              </div>
            ) : null}
            {pacing.preset === "spread" ? (
              <div className="rounded-lg border p-4"><Num id="sh" label="Spread over (hours)" value={pacing.spread_hours ?? 8} min={1} onChange={(v) => patch({ preset: "spread", spread_hours: v ?? 8 })} /></div>
            ) : null}
            {risk !== "safe" ? (
              <div role="alert" className="space-y-3 rounded-lg border border-warning bg-warning/15 p-4 text-sm">
                <p className="flex gap-2 font-medium"><TriangleAlert className="size-4 shrink-0" aria-hidden /> {risk === "risky" ? "This is very fast." : "This is faster than Safe."}</p>
                <p>Sending quickly makes it more likely that WhatsApp flags your number and blocks it. Safe is slower, and it is the most reliable way to keep your number working.</p>
                <label className="flex items-center gap-2"><Checkbox checked={understand} onCheckedChange={(v) => setUnderstand(v === true)} /> I understand the risk and want to use this speed.</label>
              </div>
            ) : null}
            <div className="pt-2"><PacingTimeline pacing={pacing} people={audience.length} /></div>
          </fieldset>
        </section>
      ) : null}

      {step === 3 ? (
        <section className="space-y-8" aria-label="When and retries">
          <fieldset className="space-y-3">
            <legend className="mb-1 text-sm font-medium">When to start</legend>
            {[[false, "Start as soon as I press Start"], [true, "Start later"]].map(([v, t]) => (
              <label key={String(v)} className={cn("flex cursor-pointer items-center gap-3 rounded-md border p-3 text-sm", startLater === v && "border-brand bg-accent")}>
                <input type="radio" name="start" checked={startLater === v} onChange={() => setStartLater(v as boolean)} className="accent-[var(--brand)]" /> {t as string}
              </label>
            ))}
            {startLater ? (
              <div className="space-y-2"><Label htmlFor="sat">Start at</Label><Input id="sat" type="datetime-local" value={startAt} onChange={(e) => setStartAt(e.target.value)} className="max-w-xs" /><p className="text-sm text-muted-foreground">In your browser's time ({Intl.DateTimeFormat().resolvedOptions().timeZone}). We keep the credits aside until it starts.</p></div>
            ) : null}
          </fieldset>
          <fieldset className="space-y-3">
            <legend className="mb-1 text-sm font-medium">When messages may go out</legend>
            {[[false, "Any time, day or night"], [true, "Only between certain times"]].map(([v, t]) => (
              <label key={String(v)} className={cn("flex cursor-pointer items-center gap-3 rounded-md border p-3 text-sm", windowOn === v && "border-brand bg-accent")}>
                <input type="radio" name="win" checked={windowOn === v} onChange={() => setWindowOn(v as boolean)} className="accent-[var(--brand)]" /> {t as string}
              </label>
            ))}
            {windowOn ? (
              <div className="space-y-4 rounded-lg border p-4">
                <div className="flex flex-wrap gap-2">{DAYS.map((d, i) => { const n = i + 1; const on = win.days.includes(n); return <button key={d} type="button" aria-pressed={on} onClick={() => setWin({ ...win, days: on ? win.days.filter((x) => x !== n) : [...win.days, n].sort() })} className={cn("rounded-md border px-3 py-1.5 text-sm", on ? "border-brand bg-accent font-medium" : "text-muted-foreground")}>{d}</button>; })}</div>
                <div className="flex flex-wrap items-end gap-4"><div className="space-y-2"><Label htmlFor="wf">From</Label><Input id="wf" type="time" value={win.from} onChange={(e) => setWin({ ...win, from: e.target.value })} /></div><div className="space-y-2"><Label htmlFor="wt">Until</Label><Input id="wt" type="time" value={win.to} onChange={(e) => setWin({ ...win, to: e.target.value })} /></div></div>
                <p className="text-sm text-muted-foreground">Outside these times the campaign waits, then carries on by itself. Times are in IST.</p>
              </div>
            ) : null}
          </fieldset>
          <fieldset className="space-y-3">
            <legend className="mb-1 text-sm font-medium">If a message fails</legend>
            {([["auto", "Retry for me", "Up to 3 more tries: after about 15 minutes, 2 hours, then 12 hours. People who are not on WhatsApp are never retried."], ["manual", "I will retry them myself", "Failed people are listed on the campaign page with a Retry button, and you choose which to retry."]] as const).map(([v, t, d]) => (
              <label key={v} className={cn("flex cursor-pointer items-start gap-3 rounded-md border p-3 text-sm", retryMode === v && "border-brand bg-accent")}>
                <input type="radio" name="retry" checked={retryMode === v} onChange={() => setRetryMode(v)} className="mt-1 accent-[var(--brand)]" />
                <span><span className="block font-medium">{t}{v === "auto" ? <span className="ml-2 text-xs font-normal text-muted-foreground">Recommended</span> : null}</span><span className="block text-muted-foreground">{d}</span></span>
              </label>
            ))}
            <p className="text-sm text-muted-foreground">You are only charged for messages that actually go out, never twice for the same person.</p>
          </fieldset>
        </section>
      ) : null}

      {step === 4 ? (
        <section className="space-y-6" aria-label="Review">
          <dl className="divide-y overflow-hidden rounded-lg border text-sm">
            <Row k="Campaign" v={name} />
            <Row k="Sending to" v={specific !== null ? `${specific} chosen people` : `${formatNumber(audience.length)} people${tag ? ` tagged "${tag}"` : ""}`} />
            <Row k="From" v={chosen.map((a) => a.display_name ?? "WhatsApp").join(", ") + (chosen.length > 1 ? ` (${{ even: "spread evenly", fill: "one after another", sticky: "usual number first" }[distribution]})` : "")} />
            <Row k="Speed" v={`${presetInfo[pacing.preset].title}, about ${duration(finish)}`} />
            <Row k="Starts" v={startLater && startAt ? new Intl.DateTimeFormat("en-IN", { dateStyle: "medium", timeStyle: "short" }).format(new Date(startAt)) : "As soon as you press Start"} />
            <Row k="Sends" v={windowOn ? `${win.from} to ${win.to}, ${win.days.length === 7 ? "every day" : win.days.map((d) => DAYS[d - 1]).join(", ")}` : "Any time"} />
            <Row k="If a message fails" v={retryMode === "auto" ? "Retried automatically" : "You retry them"} />
            {abOn ? <Row k="A/B test" v={`${variants.length} versions, ${abMode === "test" ? `${abPercent}% test then you pick` : "split evenly"}`} /> : null}
            <Row k="Estimated cost" v={`${formatPaise(cost)} (about ${formatPaise(perMessage)} per message)`} />
            <Row k="Your credits" v={credits.data ? formatPaise(credits.data.available_paise) : "…"} />
          </dl>
          {short ? <p role="alert" className="text-sm text-destructive">You need about {formatPaise(cost - (credits.data?.available_paise ?? 0))} more credits to send this. <Link to="/settings/billing" className="underline underline-offset-4">Add credits</Link></p> : null}
          <p className="text-sm text-muted-foreground">WhatsApp can block numbers that send too much too fast. We pace messages and cap each day to protect yours.</p>
        </section>
      ) : null}

      <div className="mt-10 flex items-center justify-between">
        <Button variant="ghost" onClick={() => (step === 0 ? navigate({ to: "/campaigns" }) : setStep(step - 1))}>{step === 0 ? "Cancel" : "Back"}</Button>
        {step < steps.length - 1 ? (
          <Button variant="brand" disabled={!canNext} onClick={() => setStep(step + 1)}>Next</Button>
        ) : (
          <div className="flex gap-2">
            <Button variant="outline" disabled={chosen.length === 0 || save.isPending} onClick={() => save.mutate(false)}>Save draft</Button>
            <Button variant="brand" disabled={!canNext || save.isPending} onClick={() => save.mutate(true)}>{startsIso ? "Schedule campaign" : "Start sending"}</Button>
          </div>
        )}
      </div>
    </div>
  );
}

function Num({ id, label, value, onChange, min, placeholder }: { id: string; label: string; value: number | ""; onChange: (v: number | null) => void; min: number; placeholder?: string }) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{label}</Label>
      <Input id={id} type="number" inputMode="numeric" min={min} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value === "" ? null : Math.max(min, Number(e.target.value)))} />
    </div>
  );
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex justify-between gap-6 px-4 py-3">
      <dt className="shrink-0 text-muted-foreground">{k}</dt>
      <dd className="text-right font-medium">{v}</dd>
    </div>
  );
}
