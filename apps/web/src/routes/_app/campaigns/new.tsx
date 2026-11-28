import { useEffect, useMemo, useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Gauge, Layers, Plus, Settings2, ShieldCheck, TriangleAlert, X, Zap, Clock } from "lucide-react";
import { toast } from "sonner";
import { LibraryPicker, SaveToLibrary } from "@/components/app/library-picker";
import { PacingTimeline } from "@/components/app/pacing-timeline";
import { PhonePreview } from "@/components/app/phone-preview";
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

const steps = [
  { title: "Who gets it", hint: "Pick the people" },
  { title: "Your message", hint: "Write it once" },
  { title: "Numbers and speed", hint: "Keep your number safe" },
  { title: "When and retries", hint: "Start time and failures" },
  { title: "Review", hint: "Check and send" },
] as const;
const stepHelp = [
  "Choose who should get this message. People who asked to stop are always left out.",
  "Write the message. Use your saved messages, add each person's name, and see exactly how it looks on their phone.",
  "Choose which WhatsApp number sends it, and how fast. Slower is safer for your number.",
  "Decide when it starts, which hours it may send in, and what happens when a message fails.",
  "Check everything. Nothing is sent until you press the green button.",
];
const presetIcon = { safe: ShieldCheck, batches: Layers, spread: Clock, quick: Zap, custom: Settings2 } as const;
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

/** Words in single braces with no "|" and no fallback are read as contact fields, and come out empty when the person has none. */
function oddFields(body: string): string[] {
  const out: string[] = [];
  for (const m of body.matchAll(/\{([^}|]*)\}/g)) {
    const inner = m[1];
    if (inner.includes(":")) continue;
    const k = inner.trim();
    if (k && k !== "name" && k !== "phone" && !out.includes(k)) out.push(k);
  }
  return out;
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

  const fieldKeys = useMemo(() => {
    const k = new Set<string>();
    for (const c of contacts.data?.contacts ?? []) for (const key of Object.keys((c as Contact & { fields?: Record<string, string> }).fields ?? {})) k.add(key);
    return [...k].slice(0, 6);
  }, [contacts.data]);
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

  const goto = (i: number) => { if (i < step) setStep(i); };
  const sample = preview(body, false, nameFallback);
  const sampleMissing = preview(body, true, nameFallback);
  const next = () => setStep(step + 1);
  const paceName = presetInfo[pacing.preset].title;
  const hint =
    step === 0 && audience.length === 0 && specific === null ? "Add contacts first, then come back."
    : step === 2 && chosen.length === 0 ? "Tick at least one WhatsApp number."
    : step === 2 && needsAck && !understand ? "Tick the box about the faster speed to continue."
    : step === 3 && startLater && !startAt ? "Pick a start time."
    : step === 4 && short ? "You need more credits to send this."
    : null;

  return (
    <div className="mx-auto max-w-6xl">
      <PageHeader title={edit ? "Edit campaign" : "New campaign"} description="Five short steps. Nothing is sent until you press the green button at the end." />
      <div className="grid gap-8 lg:grid-cols-[14rem_minmax(0,1fr)] lg:gap-12">
        <div className="space-y-6 lg:sticky lg:top-24 lg:self-start">
        <nav aria-label="Steps">
          <ol className="flex gap-1 overflow-x-auto lg:flex-col lg:gap-0.5">
            {steps.map((st, i) => {
              const done = i < step;
              return (
                <li key={st.title} className="shrink-0">
                  <button type="button" onClick={() => goto(i)} disabled={i > step} aria-current={i === step ? "step" : undefined}
                    className={cn("flex w-full items-start gap-3 rounded-md px-3 py-2 text-left transition-colors", i === step ? "bg-accent" : done ? "hover:bg-accent/60" : "cursor-default opacity-60")}>
                    <span className={cn("mt-0.5 flex size-5 shrink-0 items-center justify-center rounded-full border text-xs font-medium", done && "border-brand bg-brand text-brand-foreground", i === step && "border-foreground")}>{done ? <Check className="size-3" /> : i + 1}</span>
                    <span className="min-w-0"><span className={cn("block text-sm", i === step && "font-semibold")}>{st.title}</span><span className="hidden text-xs text-muted-foreground lg:block">{st.hint}</span></span>
                  </button>
                </li>
              );
            })}
          </ol>
        </nav>
        <aside aria-label="Summary" className="hidden lg:block">
          <div className="space-y-4 rounded-lg border bg-card p-4 text-sm">
            <h3 className="text-sm font-semibold">Your campaign</h3>
            <dl className="space-y-3">
              <div><dt className="text-xs text-muted-foreground">Name</dt><dd className="truncate font-medium">{name || <span className="text-muted-foreground">Not named yet</span>}</dd></div>
              <div><dt className="text-xs text-muted-foreground">People</dt><dd className="tabular font-medium">{formatNumber(audience.length)}{tag ? <span className="font-normal text-muted-foreground"> · {tag}</span> : null}</dd></div>
              <div><dt className="text-xs text-muted-foreground">From</dt><dd className="font-medium">{chosen.length ? chosen.map((a) => a.display_name ?? "WhatsApp").join(", ") : <span className="font-normal text-muted-foreground">Not chosen yet</span>}</dd></div>
              <div><dt className="text-xs text-muted-foreground">Pace</dt><dd className="font-medium">{paceName}{audience.length ? <span className="tabular font-normal text-muted-foreground"> · about {duration(finish)}</span> : null}</dd></div>
            </dl>
            <div className="space-y-1.5 border-t pt-4">
              <div className="flex justify-between"><span className="text-muted-foreground">Estimated cost</span><span className="tabular font-semibold">{formatPaise(cost)}</span></div>
              <div className="flex justify-between"><span className="text-muted-foreground">Your credits</span><span className={cn("tabular", short && "font-medium text-destructive")}>{credits.data ? formatPaise(credits.data.available_paise) : "…"}</span></div>
            </div>
            {short ? <p className="text-xs text-destructive">Not enough credits yet.</p> : null}
          </div>
        </aside>
        </div>

        <div className="min-w-0">
          <header className="mb-6 border-b pb-5">
            <p className="text-xs font-medium text-muted-foreground">Step {step + 1} of {steps.length}</p>
            <h2 className="mt-1 text-xl font-semibold tracking-tight">{steps[step].title}</h2>
            <p className="mt-1.5 max-w-prose text-sm text-muted-foreground">{stepHelp[step]}</p>
          </header>

          {step === 0 ? (
            <section className="space-y-8" aria-label="Who">
              <div className="space-y-2">
                <Label htmlFor="cname">Give it a name</Label>
                <Input id="cname" value={name} onChange={(e) => setName(e.target.value)} placeholder="For example: Diwali offer" className="max-w-md" />
                <p className="text-sm text-muted-foreground">Only you see this. It helps you find the campaign later.</p>
              </div>
              {specific !== null ? (
                <p className="rounded-lg border bg-muted/40 px-4 py-3 text-sm">This campaign goes to a specific list of <strong className="tabular font-medium">{specific}</strong> people, chosen when it was copied.</p>
              ) : (
                <fieldset className="space-y-3">
                  <legend className="text-sm font-medium">Send it to</legend>
                  <div className="grid gap-2 sm:grid-cols-2">
                    {[{ id: null, label: "Everyone", n: all.length, sub: "All contacts who have not opted out" }, ...tags.map(([t, n]) => ({ id: t, label: t, n, sub: "People with this tag" }))].map((o) => (
                      <label key={o.id ?? "all"} className={cn("flex cursor-pointer items-center gap-3 rounded-lg border p-4 transition-colors hover:bg-accent/50", tag === o.id && "border-brand bg-accent ring-1 ring-brand")}>
                        <input type="radio" name="aud" checked={tag === o.id} onChange={() => setTag(o.id)} className="accent-[var(--brand)]" />
                        <span className="min-w-0 flex-1"><span className="block text-sm font-medium">{o.label}</span><span className="block text-xs text-muted-foreground">{o.sub}</span></span>
                        <span className="tabular text-sm"><span className="font-semibold">{formatNumber(o.n)}</span> <span className="text-muted-foreground">people</span></span>
                      </label>
                    ))}
                  </div>
                  {all.length === 0 ? <p className="text-sm text-muted-foreground">You have no contacts yet. <Link to="/contacts" className="underline underline-offset-4">Add some first.</Link></p> : <p className="text-sm text-muted-foreground">Want a smaller group? Tag people in Contacts, then pick the tag here.</p>}
                </fieldset>
              )}
            </section>
          ) : null}

          {step === 1 ? (
            <section className="space-y-8" aria-label="Message">
              <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_16rem]">
                <div className="space-y-4">
                  {abOn ? (
                    <div role="tablist" aria-label="Message versions" className="flex flex-wrap items-center gap-1">
                      {variants.map((v) => <button key={v.key} role="tab" type="button" aria-selected={active === v.key} onClick={() => setActive(v.key)} className={cn("rounded-md border px-3 py-1.5 text-sm transition-colors", active === v.key ? "border-brand bg-accent font-medium" : "text-muted-foreground hover:text-foreground")}>Version {v.key}</button>)}
                      {variants.length < 3 ? <Button type="button" size="sm" variant="ghost" onClick={addVariant}><Plus /> Add version</Button> : null}
                    </div>
                  ) : null}
                  <div className="flex flex-wrap items-center gap-2">
                    <LibraryPicker onPick={(t) => updateVariant(active, t)} />
                    <SaveToLibrary body={body} />
                    {abOn && variants.length > 2 ? <Button type="button" size="sm" variant="ghost" onClick={() => removeVariant(active)}><X /> Remove version {active}</Button> : null}
                  </div>
                  <div className="space-y-2">
                    <Label htmlFor="body" className="sr-only">Message</Label>
                    <Textarea id="body" rows={9} value={body} onChange={(e) => updateVariant(active, e.target.value)} placeholder="Write your message here…" className="text-[0.9375rem] leading-relaxed" />
                    {oddFields(body).length > 0 ? (
                      <p role="status" className="rounded-md bg-warning/20 px-3 py-2 text-sm">
                        {oddFields(body).map((f) => `{${f}}`).join(", ")} is read as a contact field, so it will be left out for anyone without it. For plain text, remove the braces. For a choice between words, write {"{Hi|Hello}"}. For a fallback, write {`{${oddFields(body)[0]}:word}`}.
                      </p>
                    ) : null}
                    <p className="tabular text-right text-xs text-muted-foreground">{body.length} characters</p>
                  </div>
                  <div className="rounded-lg border p-4">
                    <p className="text-sm font-medium">Personalise it</p>
                    <p className="mt-0.5 text-sm text-muted-foreground">Tap to add. Each person sees their own details.</p>
                    <div className="mt-3 flex flex-wrap gap-2">
                      {[["{name:there}", "Their name"], ...fieldKeys.map((k) => [`{${k}}`, k]), ["{Hi|Hello|Namaste}", "Vary the wording"]].map(([v, label]) => (
                        <Button key={v} type="button" size="sm" variant="secondary" onClick={() => updateVariant(active, `${body}${body && !body.endsWith(" ") && !body.endsWith("\n") ? " " : ""}${v}`)} title={v}>{label}</Button>
                      ))}
                    </div>
                    <p className="mt-3 text-xs text-muted-foreground">“Their name” becomes the name, or “there” when we do not have it. “Vary the wording” picks one of the options at random so messages do not look copied.</p>
                  </div>
                  {usesName ? (
                    <div className="grid gap-4 rounded-lg border p-4 sm:grid-cols-[1fr_auto] sm:items-end">
                      <div className="space-y-2"><Label htmlFor="fb">If someone has no name, say</Label><Input id="fb" value={nameFallback} onChange={(e) => setNameFallback(e.target.value)} placeholder="there" className="max-w-xs" /></div>
                      <p className={cn("text-sm", audience.noName > 0 ? "text-foreground" : "text-muted-foreground")}>{audience.noName > 0 ? <><span className="tabular font-semibold">{audience.noName}</span> of {audience.length} people have no name.</> : "Everyone here has a name."}</p>
                    </div>
                  ) : null}
                </div>
                <aside className="space-y-4 xl:sticky xl:top-24 xl:self-start" aria-label="Preview">
                  <p className="text-sm font-medium">How it looks</p>
                  <PhonePreview name="Asha Verma" text={sample} label="Preview for someone with a name" />
                  {usesName ? <PhonePreview name="+91 98•••••345" text={sampleMissing} label="Preview for someone with no name" /> : null}
                </aside>
              </div>

              <div className="rounded-lg border">
                <label className="flex cursor-pointer items-start gap-3 p-4 text-sm">
                  <Checkbox checked={abOn} onCheckedChange={(v) => { const on = v === true; setAbOn(on); if (on && variants.length < 2) setVariants([...variants, { key: "B", body: variants[0].body }]); }} className="mt-0.5" />
                  <span><span className="font-medium">Test two versions (A/B)</span><span className="block text-muted-foreground">See which message gets more replies. You choose the winner.</span></span>
                </label>
                {abOn ? (
                  <div className="space-y-3 border-t bg-muted/30 p-4">
                    {[["test", "Test first, then I pick the winner", "A small group gets the versions now. After you see the replies, you choose one and everyone else gets it."], ["split", "Split everyone evenly", "Everyone gets one version. Compare the replies afterwards."]].map(([m, t, d]) => (
                      <label key={m} className={cn("flex cursor-pointer items-start gap-3 rounded-md border bg-background p-3 text-sm", abMode === m && "border-brand ring-1 ring-brand")}>
                        <input type="radio" name="abm" checked={abMode === m} onChange={() => setAbMode(m as "test" | "split")} className="mt-1 accent-[var(--brand)]" />
                        <span><span className="block font-medium">{t}</span><span className="block text-muted-foreground">{d}</span></span>
                      </label>
                    ))}
                    {abMode === "test" ? (
                      <div className="flex flex-wrap items-center gap-2 text-sm"><Label htmlFor="pct">Test group</Label>
                        <select id="pct" value={abPercent} onChange={(e) => setAbPercent(Number(e.target.value))} className="h-10 rounded-md border bg-background px-2 text-foreground">{[10, 20, 30, 50].map((p) => <option key={p} value={p}>{p}% of the list (about {Math.ceil(audience.length * p / 100)} people)</option>)}</select>
                      </div>
                    ) : null}
                    {audience.length < 1000 ? <p className="text-sm text-muted-foreground">With fewer than about 500 people per version, a difference can be luck. Treat the result as a hint, not proof.</p> : null}
                  </div>
                ) : null}
              </div>
            </section>
          ) : null}

          {step === 2 ? (
            <section className="space-y-10" aria-label="Numbers and speed">
              <fieldset className="space-y-3">
                <legend className="text-sm font-medium">Which number sends it</legend>
                {connected.length === 0 ? <p className="text-sm text-destructive" role="alert">You have no connected WhatsApp number. <Link to="/settings" className="underline underline-offset-4">Connect one in Settings.</Link></p> : null}
                <div className="grid gap-2 sm:grid-cols-2">
                  {connected.map((a) => (
                    <label key={a.id} className={cn("flex cursor-pointer items-center gap-3 rounded-lg border p-4 transition-colors hover:bg-accent/50", accountIds.includes(a.id) && "border-brand bg-accent ring-1 ring-brand")}>
                      <Checkbox checked={accountIds.includes(a.id)} onCheckedChange={(v) => setAccountIds(v === true ? [...accountIds, a.id] : accountIds.filter((x) => x !== a.id))} />
                      <span className="min-w-0 flex-1"><span className="block text-sm font-medium">{a.display_name ?? "WhatsApp"}</span><span className="tabular block text-sm text-muted-foreground">{a.phone_e164}</span></span>
                      <span className="text-right text-xs text-muted-foreground"><span className="tabular block">Up to {a.daily_cap} a day</span><span className="block">Health {a.health_score}%</span></span>
                    </label>
                  ))}
                </div>
                {chosen.length > 1 ? (
                  <div className="space-y-3 rounded-lg border p-4">
                    <p className="text-sm font-medium">How to share the messages</p>
                    <div role="radiogroup" className="grid gap-2 sm:grid-cols-3">
                      {([["even", "Spread evenly", "Recommended"], ["fill", "Fill one first", "Use the first number up, then the next"], ["sticky", "Usual number", "Keep each person with the number they already chat with"]] as const).map(([v, t, d]) => (
                        <label key={v} className={cn("cursor-pointer rounded-md border p-3 text-sm", distribution === v && "border-brand bg-accent ring-1 ring-brand")}>
                          <input type="radio" name="dist" className="sr-only" checked={distribution === v} onChange={() => setDistribution(v)} />
                          <span className="block font-medium">{t}</span><span className="block text-muted-foreground">{d}</span>
                        </label>
                      ))}
                    </div>
                    <p className="flex gap-2 text-sm text-muted-foreground"><TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden /><span>More numbers means less load on each one. It does not make it safe to message people who did not agree to hear from you, because they can still report the message.</span></p>
                  </div>
                ) : null}
              </fieldset>

              <fieldset className="space-y-3">
                <legend className="text-sm font-medium">How fast it goes</legend>
                <div role="radiogroup" className="grid gap-2 sm:grid-cols-2">
                  {(Object.keys(presetInfo) as Pacing["preset"][]).map((k) => {
                    const Icon = presetIcon[k];
                    const r = riskOf(presets[k]);
                    return (
                      <label key={k} className={cn("flex cursor-pointer gap-3 rounded-lg border p-4 transition-colors hover:bg-accent/50", pacing.preset === k && "border-brand bg-accent ring-1 ring-brand")}>
                        <input type="radio" name="pace" className="sr-only" checked={pacing.preset === k} onChange={() => setPreset(k)} />
                        <Icon className="mt-0.5 size-5 shrink-0 text-muted-foreground" aria-hidden />
                        <span className="min-w-0 flex-1">
                          <span className="flex items-center justify-between gap-2"><span className="text-sm font-medium">{presetInfo[k].title}</span>{presetInfo[k].tag ? <StatusBadge tone="success" label={presetInfo[k].tag!} /> : k !== "custom" ? <span className="text-xs text-muted-foreground">{r === "safe" ? "Safe" : r === "faster" ? "Faster" : "Risky"}</span> : null}</span>
                          <span className="mt-1 block text-sm text-muted-foreground">{presetInfo[k].line}</span>
                        </span>
                      </label>
                    );
                  })}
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
                {pacing.preset === "spread" ? <div className="rounded-lg border p-4"><Num id="sh" label="Spread over (hours)" value={pacing.spread_hours ?? 8} min={1} onChange={(v) => patch({ preset: "spread", spread_hours: v ?? 8 })} /></div> : null}
                {risk !== "safe" ? (
                  <div role="alert" className="space-y-3 rounded-lg border border-warning bg-warning/15 p-4 text-sm">
                    <p className="flex gap-2 font-medium"><TriangleAlert className="size-4 shrink-0" aria-hidden /> {risk === "risky" ? "This is very fast." : "This is faster than Safe."}</p>
                    <p>Sending quickly makes it more likely that WhatsApp flags your number and blocks it. Safe is slower, and it is the most reliable way to keep your number working.</p>
                    <label className="flex items-center gap-2"><Checkbox checked={understand} onCheckedChange={(v) => setUnderstand(v === true)} /> I understand the risk and want this speed.</label>
                  </div>
                ) : null}
                <div className="rounded-lg border bg-card p-4"><p className="mb-3 flex items-center gap-2 text-sm font-medium"><Gauge className="size-4 text-muted-foreground" aria-hidden /> What this looks like</p><PacingTimeline pacing={pacing} people={audience.length} /></div>
              </fieldset>
            </section>
          ) : null}

          {step === 3 ? (
            <section className="space-y-10" aria-label="When and retries">
              <fieldset className="space-y-3">
                <legend className="text-sm font-medium">When to start</legend>
                <Seg value={startLater} onChange={setStartLater} options={[[false, "Right away", "As soon as you press start"], [true, "Later", "Pick a date and time"]]} />
                {startLater ? <div className="space-y-2 rounded-lg border p-4"><Label htmlFor="sat">Start at</Label><Input id="sat" type="datetime-local" value={startAt} onChange={(e) => setStartAt(e.target.value)} className="max-w-xs" /><p className="text-sm text-muted-foreground">In your browser's time ({Intl.DateTimeFormat().resolvedOptions().timeZone}). We keep the credits aside until it starts.</p></div> : null}
              </fieldset>
              <fieldset className="space-y-3">
                <legend className="text-sm font-medium">Which hours it may send in</legend>
                <Seg value={windowOn} onChange={setWindowOn} options={[[false, "Any time", "Day and night"], [true, "Only certain hours", "Pauses outside them, then carries on"]]} />
                {windowOn ? (
                  <div className="space-y-4 rounded-lg border p-4">
                    <div className="flex flex-wrap gap-2">{DAYS.map((d, i) => { const n = i + 1; const on = win.days.includes(n); return <button key={d} type="button" aria-pressed={on} onClick={() => setWin({ ...win, days: on ? win.days.filter((x) => x !== n) : [...win.days, n].sort() })} className={cn("rounded-md border px-3 py-1.5 text-sm transition-colors", on ? "border-brand bg-accent font-medium" : "text-muted-foreground hover:text-foreground")}>{d}</button>; })}</div>
                    <div className="flex flex-wrap items-end gap-4"><div className="space-y-2"><Label htmlFor="wf">From</Label><Input id="wf" type="time" value={win.from} onChange={(e) => setWin({ ...win, from: e.target.value })} /></div><div className="space-y-2"><Label htmlFor="wt">Until</Label><Input id="wt" type="time" value={win.to} onChange={(e) => setWin({ ...win, to: e.target.value })} /></div></div>
                    <p className="text-sm text-muted-foreground">Times are in IST. Outside these hours the campaign waits by itself.</p>
                  </div>
                ) : null}
              </fieldset>
              <fieldset className="space-y-3">
                <legend className="text-sm font-medium">If a message does not go through</legend>
                <Seg value={retryMode} onChange={setRetryMode} options={[["auto", "Retry for me", "Up to 3 more tries, after about 15 minutes, 2 hours and 12 hours"], ["manual", "I will retry them", "Failed people are listed with a Retry button"]]} />
                <p className="text-sm text-muted-foreground">People who are not on WhatsApp are never retried. You are only charged for messages that really go out, never twice for the same person.</p>
              </fieldset>
            </section>
          ) : null}

          {step === 4 ? (
            <section className="space-y-6" aria-label="Review">
              {[
                { title: "People", at: 0, rows: [["Name", name], ["Sending to", specific !== null ? `${specific} chosen people` : `${formatNumber(audience.length)} people${tag ? ` tagged "${tag}"` : ""}`]] },
                { title: "Message", at: 1, rows: [["Text", variants[0].body.length > 90 ? `${variants[0].body.slice(0, 90)}…` : variants[0].body], ...(abOn ? [["A/B test", `${variants.length} versions, ${abMode === "test" ? `${abPercent}% test, then you pick` : "split evenly"}`]] : []), ...(usesName ? [["No name", `We say “${nameFallback || "…"}”`]] : [])] },
                { title: "Sending", at: 2, rows: [["From", chosen.map((a) => a.display_name ?? "WhatsApp").join(", ") + (chosen.length > 1 ? ` (${{ even: "spread evenly", fill: "one after another", sticky: "usual number first" }[distribution]})` : "")], ["Speed", `${paceName}, about ${duration(finish)}`]] },
                { title: "Timing", at: 3, rows: [["Starts", startLater && startAt ? new Intl.DateTimeFormat("en-IN", { dateStyle: "medium", timeStyle: "short" }).format(new Date(startAt)) : "Right away"], ["Hours", windowOn ? `${win.from} to ${win.to}, ${win.days.length === 7 ? "every day" : win.days.map((d) => DAYS[d - 1]).join(", ")}` : "Any time"], ["If a message fails", retryMode === "auto" ? "Retried automatically" : "You retry them"]] },
              ].map((g) => (
                <div key={g.title} className="overflow-hidden rounded-lg border">
                  <div className="flex items-center justify-between border-b bg-muted/40 px-4 py-2.5"><h3 className="text-sm font-semibold">{g.title}</h3><button type="button" onClick={() => setStep(g.at)} className="text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline">Change</button></div>
                  <dl className="divide-y text-sm">{g.rows.map(([k, v]) => <div key={k} className="flex justify-between gap-6 px-4 py-2.5"><dt className="shrink-0 text-muted-foreground">{k}</dt><dd className="text-right">{v}</dd></div>)}</dl>
                </div>
              ))}
              {short ? <p role="alert" className="rounded-lg bg-destructive/10 px-4 py-3 text-sm text-destructive">You need about {formatPaise(cost - (credits.data?.available_paise ?? 0))} more credits to send this. <Link to="/settings/billing" className="underline underline-offset-4">Add credits</Link></p> : null}
              <p className="text-sm text-muted-foreground">WhatsApp can block numbers that send too much too fast. We pace messages and cap each day to protect yours.</p>
            </section>
          ) : null}

          <footer className="sticky bottom-0 z-10 mt-10 flex items-center justify-between gap-4 border-t bg-background/95 py-4 backdrop-blur supports-[backdrop-filter]:bg-background/80">
            <Button variant="ghost" onClick={() => (step === 0 ? navigate({ to: "/campaigns" }) : setStep(step - 1))}>{step === 0 ? "Cancel" : "Back"}</Button>
            <div className="flex items-center gap-3">
              {hint ? <p className="hidden text-sm text-muted-foreground sm:block" role="status">{hint}</p> : null}
              {step < steps.length - 1 ? (
                <Button variant="brand" size="lg" disabled={!canNext} onClick={next}>Next: {steps[step + 1].title}</Button>
              ) : (
                <>
                  <Button variant="outline" size="lg" disabled={chosen.length === 0 || save.isPending} onClick={() => save.mutate(false)}>Save draft</Button>
                  <Button variant="brand" size="lg" disabled={!canNext || save.isPending} onClick={() => save.mutate(true)}>{save.isPending ? "Working…" : startsIso ? "Schedule campaign" : "Start sending"}</Button>
                </>
              )}
            </div>
          </footer>
        </div>

      </div>
    </div>
  );
}

function Seg<T extends string | boolean>({ value, onChange, options }: { value: T; onChange: (v: T) => void; options: [T, string, string][] }) {
  return (
    <div role="radiogroup" className="grid gap-2 sm:grid-cols-2">
      {options.map(([v, t, d]) => (
        <label key={String(v)} className={cn("flex cursor-pointer flex-col rounded-lg border p-4 transition-colors hover:bg-accent/50", value === v && "border-brand bg-accent ring-1 ring-brand")}>
          <input type="radio" className="sr-only" checked={value === v} onChange={() => onChange(v)} />
          <span className="text-sm font-medium">{t}</span><span className="mt-0.5 text-sm text-muted-foreground">{d}</span>
        </label>
      ))}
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
