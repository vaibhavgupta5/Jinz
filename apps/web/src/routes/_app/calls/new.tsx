import { useEffect, useMemo, useRef, useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Check, FileAudio, Phone, Plus, Sparkles, Square, Trash2, TriangleAlert, Upload, Volume2 } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, q, uploadClip, type Contact, type VoiceSetup } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/calls/new")({ component: NewCallCampaign });

function Section({ n, title, hint, children }: { n: number; title: string; hint: string; children: React.ReactNode }) {
  return (
    <section className="rounded-xl border bg-card p-5 sm:p-6">
      <div className="mb-4 flex items-start gap-3">
        <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-semibold tabular">{n}</span>
        <div><h2 className="text-base font-semibold leading-6">{title}</h2><p className="text-sm text-muted-foreground">{hint}</p></div>
      </div>
      <div className="space-y-4 sm:pl-9">{children}</div>
    </section>
  );
}

function Segmented<T extends string>({ value, onChange, options, label }: { value: T; onChange: (v: T) => void; options: [T, string][]; label: string }) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex gap-1 rounded-md bg-muted p-0.5 text-sm">
      {options.map(([v, text]) => (
        <button key={v} type="button" role="radio" aria-checked={value === v} onClick={() => onChange(v)} className={cn("rounded px-3 py-1 transition-colors", value === v ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}>{text}</button>
      ))}
    </div>
  );
}

/** Plays a text with the browser's own voices. Only a preview: the real call uses Edesy's standard voice. */
function useSpeech(lang: string) {
  const [speaking, setSpeaking] = useState(false);
  const ok = typeof window !== "undefined" && "speechSynthesis" in window;
  useEffect(() => () => { if (ok) window.speechSynthesis.cancel(); }, [ok]);
  return {
    ok, speaking,
    stop: () => { if (ok) window.speechSynthesis.cancel(); setSpeaking(false); },
    speak: (text: string) => {
      if (!ok || !text.trim()) return;
      window.speechSynthesis.cancel();
      const u = new SpeechSynthesisUtterance(text);
      u.lang = lang;
      const v = window.speechSynthesis.getVoices().find((x) => x.lang.replace("_", "-").toLowerCase() === lang.toLowerCase()) ?? window.speechSynthesis.getVoices().find((x) => x.lang.toLowerCase().startsWith(lang.slice(0, 2).toLowerCase()));
      if (v) u.voice = v;
      u.onend = () => setSpeaking(false);
      u.onerror = () => setSpeaking(false);
      setSpeaking(true);
      window.speechSynthesis.speak(u);
    },
  };
}

function NewCallCampaign() {
  const nav = useNavigate();
  const qc = useQueryClient();
  const setup = useQuery({ queryKey: ["voice-setup"], queryFn: () => api<VoiceSetup>(orgPath("/voice/setup")) });
  const contacts = useQuery({ queryKey: ["contacts", "all"], queryFn: () => api<{ contacts: Contact[] }>(orgPath("/contacts?limit=200")) });
  const credits = useQuery(q.credits());
  const [name, setName] = useState("");
  const [tag, setTag] = useState<string | null>(null);
  const [source, setSource] = useState<"text" | "audio">("text");
  const [language, setLanguage] = useState<"en-IN" | "hi-IN">("en-IN");
  const [text, setText] = useState("");
  const [fallback, setFallback] = useState("");
  const [clipId, setClipId] = useState<string | null>(null);
  const [numberId, setNumberId] = useState<string | null>(null);
  const [from, setFrom] = useState("09:00");
  const [to, setTo] = useState("21:00");
  const [attested, setAttested] = useState(false);
  const [brief, setBrief] = useState("");
  const [newNumber, setNewNumber] = useState("");
  const [preview, setPreview] = useState<{ id: string; url: string } | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const speech = useSpeech(language);

  const all = contacts.data?.contacts ?? [];
  const tags = useMemo(() => {
    const m = new Map<string, number>();
    for (const c of all) for (const t of c.tags) m.set(t, (m.get(t) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [all]);
  const people = (tag ? all.filter((c) => c.tags.includes(tag)) : all).filter((c) => c.wa_consent !== "opted_out").length;
  const s = setup.data;
  const number = numberId ?? s?.numbers[0]?.id ?? null;
  const rate = s?.rate_paise ?? 100;
  const seconds = Math.round(text.length / 14);

  const write = useMutation({
    mutationFn: () => api<{ text: string; provider: string }>(orgPath("/voice/script"), { method: "POST", body: { brief, language, seconds: 25 } }),
    onSuccess: (r) => { setText(r.text); toast.success("Written. Read it, then change anything you like."); },
    onError: (e) => toast.error((e as Error).message),
  });
  const upload = useMutation({
    mutationFn: (f: File) => uploadClip(f),
    onSuccess: (r) => { setClipId(r.id); qc.invalidateQueries({ queryKey: ["voice-setup"] }); toast.success("Recording uploaded"); },
    onError: (e) => toast.error((e as Error).message),
  });
  const addNumber = useMutation({
    mutationFn: () => api<{ id: string }>(orgPath("/voice/numbers"), { method: "POST", body: { e164: newNumber } }),
    onSuccess: (r) => { setNumberId(r.id); setNewNumber(""); qc.invalidateQueries({ queryKey: ["voice-setup"] }); },
    onError: (e) => toast.error((e as Error).message),
  });
  const removeClip = useMutation({
    mutationFn: (id: string) => api(orgPath(`/voice/clips/${id}`), { method: "DELETE" }),
    onSuccess: (_, id) => { if (clipId === id) setClipId(null); qc.invalidateQueries({ queryKey: ["voice-setup"] }); },
    onError: (e) => toast.error((e as Error).message),
  });
  const start = useMutation({
    mutationFn: () => api<{ id: string }>(orgPath("/voice/campaigns"), { method: "POST", body: { name, source, text: source === "text" ? text : null, language, clip_id: source === "audio" ? clipId : null, from_number_id: number, tag, name_fallback: fallback || null, attested, window_from: from, window_to: to } }),
    onSuccess: (r) => { qc.invalidateQueries({ queryKey: ["voice-campaigns"] }); qc.invalidateQueries({ queryKey: ["credits"] }); toast.success("Calling has started"); nav({ to: "/calls/$id", params: { id: r.id } }); },
    onError: (e) => toast.error((e as Error).message),
  });
  async function play(id: string) {
    try { const r = await api<{ url: string }>(orgPath(`/voice/clips/${id}/url`)); setPreview({ id, url: r.url }); } catch (e) { toast.error((e as Error).message); }
  }

  const ready = name.trim() && number && attested && s?.can_call && (source === "text" ? text.trim().length > 0 : !!clipId) && from < to;
  const cost = s?.own_key ? null : people * rate;
  const short = cost !== null && credits.data ? cost > credits.data.balance_paise : false;
  const field = "text-sm text-muted-foreground";

  return (
    <div className="mx-auto max-w-3xl pb-10">
      <Link to="/calls" className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-4" /> Calls</Link>
      <PageHeader title="New call campaign" description="We call each person once, play your message, and hang up. Nobody can reply on the call." />
      {s && !s.can_call ? (
        <p role="status" className="mb-5 flex items-start gap-2 rounded-lg border border-warning/40 bg-warning/10 px-4 py-3 text-sm"><TriangleAlert className="mt-0.5 size-4 shrink-0" /><span>To place calls, add your Edesy API key in <Link to="/settings" className="font-medium underline underline-offset-4">Settings</Link> first.</span></p>
      ) : null}
      <form className="space-y-5" onSubmit={(e) => { e.preventDefault(); start.mutate(); }}>
        <Section n={1} title="Who to call" hint="People who asked to stop, or are on Do Not Disturb, are always left out.">
          <div className="space-y-2"><Label htmlFor="cn">Campaign name</Label><Input id="cn" value={name} onChange={(e) => setName(e.target.value)} placeholder="For example: Diwali offer call" className="max-w-md" /></div>
          <div className="grid gap-2 sm:grid-cols-2">
            {[{ id: null as string | null, label: "Everyone", n: all.length }, ...tags.map(([t, n]) => ({ id: t as string | null, label: t, n }))].map((o) => (
              <label key={o.id ?? "all"} className={cn("flex cursor-pointer items-center gap-3 rounded-lg border p-3 transition-colors hover:bg-accent/50", tag === o.id && "border-brand bg-accent ring-1 ring-brand")}>
                <input type="radio" name="aud" checked={tag === o.id} onChange={() => setTag(o.id)} className="accent-[var(--brand)]" />
                <span className="min-w-0 flex-1 truncate text-sm font-medium">{o.label}</span><span className="tabular text-sm text-muted-foreground">{formatNumber(o.n)}</span>
              </label>
            ))}
          </div>
          {all.length === 0 && !contacts.isLoading ? <p className={field}>You have no contacts yet. <Link to="/contacts" className="underline underline-offset-4">Add some first.</Link></p> : null}
        </Section>

        <Section n={2} title="What the call says" hint="Write it and we speak it, or upload your own recording.">
          <Segmented label="Message type" value={source} onChange={setSource} options={[["text", "Write a message"], ["audio", "Upload a recording"]]} />
          {source === "text" ? (
            <>
              <div className="flex flex-wrap items-center gap-3">
                <Segmented label="Language" value={language} onChange={setLanguage} options={[["en-IN", "English"], ["hi-IN", "Hindi"]]} />
                <p className={field}>Callers hear a standard voice. Custom voices are coming later.</p>
              </div>
              <div className="rounded-lg border border-dashed p-3">
                <Label htmlFor="brief" className="flex items-center gap-1.5"><Sparkles className="size-4" /> Let AI write it</Label>
                {s && s.ai_providers.length === 0 ? (
                  <p className={cn(field, "mt-1.5")}>Add a Gemini, OpenAI or Claude key in <Link to="/settings" className="underline underline-offset-4">Settings</Link>. It uses your own key, so you pay that company directly.</p>
                ) : (
                  <div className="mt-2 flex gap-2">
                    <Input id="brief" value={brief} onChange={(e) => setBrief(e.target.value)} placeholder="20% off on all courses till Sunday, call 98XXXXXXXX to book" />
                    <Button type="button" variant="outline" disabled={brief.trim().length < 8 || write.isPending} onClick={() => write.mutate()}>{write.isPending ? "Writing…" : "Write it"}</Button>
                  </div>
                )}
              </div>
              <div className="space-y-2">
                <Label htmlFor="say">Words to speak</Label>
                <Textarea id="say" rows={6} value={text} onChange={(e) => setText(e.target.value)} placeholder="Hello {name}, this is Asha from Jinz. …" className="text-[0.9375rem] leading-relaxed" />
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className={field}>{text.length} of 1,900 characters{text.trim() ? ` · about ${Math.max(5, seconds)} seconds` : ""}. Use {"{name}"} for their name.</p>
                  {speech.ok ? (
                    <Button type="button" size="sm" variant="outline" disabled={!text.trim()} onClick={() => (speech.speaking ? speech.stop() : speech.speak(text.replace(/\{name(:[^}]*)?\}/g, fallback || "there")))}>
                      {speech.speaking ? <><Square /> Stop</> : <><Volume2 /> Listen (preview)</>}
                    </Button>
                  ) : null}
                </div>
              </div>
              <div className="space-y-2"><Label htmlFor="fb">If someone has no name, say</Label><Input id="fb" value={fallback} onChange={(e) => setFallback(e.target.value)} placeholder="there" className="max-w-xs" /></div>
            </>
          ) : (
            <>
              <input ref={file} type="file" accept="audio/mpeg,audio/mp3,audio/wav,.mp3,.wav" className="sr-only" aria-label="Choose an MP3 or WAV file" onChange={(e) => { const f = e.target.files?.[0]; if (f) upload.mutate(f); e.target.value = ""; }} />
              <Button type="button" variant="outline" disabled={upload.isPending} onClick={() => file.current?.click()}><Upload /> {upload.isPending ? "Uploading…" : "Upload MP3 or WAV"}</Button>
              <p className={field}>Up to 8 MB. Keep it short, around 30 seconds. We play it from start to end, then hang up.</p>
              {s && s.clips.length > 0 ? (
                <ul className="divide-y rounded-lg border">
                  {s.clips.map((c) => (
                    <li key={c.id} className={cn("flex flex-wrap items-center gap-3 px-3 py-2.5", clipId === c.id && "bg-accent")}>
                      <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                        <input type="radio" name="clip" checked={clipId === c.id} onChange={() => setClipId(c.id)} className="accent-[var(--brand)]" />
                        <FileAudio className="size-4 shrink-0 text-muted-foreground" />
                        <span className="min-w-0 truncate text-sm font-medium">{c.name}</span>
                        <span className="tabular text-xs text-muted-foreground">{c.bytes ? `${(c.bytes / 1024 / 1024).toFixed(1)} MB` : ""}</span>
                      </label>
                      {preview?.id === c.id ? <audio src={preview.url} controls autoPlay className="h-8 max-w-56" /> : <Button type="button" size="sm" variant="ghost" onClick={() => play(c.id)}>Play</Button>}
                      <Button type="button" size="icon" variant="ghost" aria-label={`Delete ${c.name}`} onClick={() => removeClip.mutate(c.id)}><Trash2 /></Button>
                    </li>
                  ))}
                </ul>
              ) : <p className={field}>No recordings yet.</p>}
            </>
          )}
        </Section>

        <Section n={3} title="Call from" hint="Use a number you bought on Edesy. Calls come from this number.">
          {s && s.numbers.length > 0 ? (
            <div className="grid gap-2 sm:grid-cols-2">
              {s.numbers.map((nm) => (
                <label key={nm.id} className={cn("flex cursor-pointer items-center gap-3 rounded-lg border p-3 transition-colors hover:bg-accent/50", number === nm.id && "border-brand bg-accent ring-1 ring-brand")}>
                  <input type="radio" name="num" checked={number === nm.id} onChange={() => setNumberId(nm.id)} className="accent-[var(--brand)]" />
                  <Phone className="size-4 text-muted-foreground" /><span className="tabular text-sm font-medium">{nm.e164}</span>{nm.label ? <span className="truncate text-sm text-muted-foreground">{nm.label}</span> : null}
                </label>
              ))}
            </div>
          ) : null}
          <div className="flex max-w-md gap-2">
            <Input value={newNumber} onChange={(e) => setNewNumber(e.target.value)} inputMode="tel" aria-label="Your Edesy number" placeholder="Your Edesy number, like 80 1234 5678" />
            <Button type="button" variant="outline" disabled={newNumber.replace(/\D/g, "").length < 10 || addNumber.isPending} onClick={() => addNumber.mutate()}><Plus /> Add</Button>
          </div>
          <p className={field}>Indian rules need approved numbers for promotional calls. Make sure yours is allowed for what you send.</p>
        </Section>

        <Section n={4} title="Calling hours" hint="We only call inside these hours (India time). The rest waits until the next day.">
          <div className="flex items-center gap-2"><Input type="time" value={from} onChange={(e) => setFrom(e.target.value)} aria-label="Start time" className="w-32" /><span className={field}>to</span><Input type="time" value={to} onChange={(e) => setTo(e.target.value)} aria-label="End time" className="w-32" /></div>
          {from >= to ? <p role="alert" className="text-sm text-destructive">The start time must be earlier than the end time.</p> : null}
        </Section>

        <section className="space-y-4 rounded-xl border bg-card p-5 sm:p-6">
          <label className="flex cursor-pointer items-start gap-3">
            <Checkbox checked={attested} onCheckedChange={(v) => setAttested(v === true)} className="mt-0.5" />
            <span className="text-sm">I confirm these people agreed to get calls from me and are not on the Do Not Disturb list.</span>
          </label>
          <div className="flex flex-wrap items-center justify-between gap-3 border-t pt-4">
            <p className="text-sm text-muted-foreground">
              {people ? <><span className="tabular font-medium text-foreground">{formatNumber(people)}</span> people{cost !== null ? <> · about <span className="tabular font-medium text-foreground">{formatPaise(cost)}</span> if each call lasts up to a minute ({formatPaise(rate)} a minute, only for answered calls)</> : " · billed to your Edesy account"}</> : "Pick who to call"}
              {short ? <span className="mt-1 block text-destructive">You do not have enough credits. Add credits first.</span> : null}
            </p>
            <Button type="submit" variant="brand" disabled={!ready || start.isPending || short}>{start.isPending ? "Starting…" : <><Check /> Start calling</>}</Button>
          </div>
        </section>
      </form>
    </div>
  );
}
