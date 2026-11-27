import { useMemo, useState } from "react";
import { Link, createFileRoute, useNavigate } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/app/page-header";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, q, type Contact } from "@/lib/api";
import { formatNumber, formatPaise } from "@/lib/format";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/campaigns/new")({ component: NewCampaign });

const steps = ["Who", "Message", "Review"] as const;
const SAMPLE = { name: "Asha", city: "Pune" };

/** Same rules as the server: {name:friend} fills a variable, {Hi|Hello} picks one option. */
function preview(body: string): string {
  return body.replace(/\{([^}]*)\}/g, (_, inner: string) => {
    if (inner.includes("|")) return inner.split("|")[0];
    const [key, fallback = ""] = inner.split(":");
    return (SAMPLE as Record<string, string>)[key.trim()] ?? fallback;
  });
}

function NewCampaign() {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [tag, setTag] = useState<string | null>(null);
  const [body, setBody] = useState("Hi {name:there}, ");
  const [accountId, setAccountId] = useState<string | null>(null);

  const contacts = useQuery({ queryKey: ["contacts", "all"], queryFn: () => api<{ contacts: Contact[] }>(orgPath("/contacts?limit=200")) });
  const accounts = useQuery(q.accounts());
  const credits = useQuery(q.credits());
  const templates = useQuery(q.templates());

  const tags = useMemo(() => {
    const m = new Map<string, number>();
    for (const c of contacts.data?.contacts ?? []) for (const t of c.tags) m.set(t, (m.get(t) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [contacts.data]);
  const all = (contacts.data?.contacts ?? []).filter((c) => c.wa_consent !== "opted_out");
  const audience = tag ? all.filter((c) => c.tags.includes(tag)) : all;
  const usable = (accounts.data?.accounts ?? []).filter((a) => a.status === "connected");
  const account = usable.find((a) => a.id === accountId) ?? usable[0];
  const perMessage = 10; // paise; the server's price list is the source of truth and is shown after saving
  const cost = audience.length * perMessage;
  const short = credits.data ? cost > credits.data.available_paise : false;

  const create = useMutation({
    mutationFn: async (start: boolean) => {
      const c = await api<{ id: string }>(orgPath("/campaigns"), { method: "POST", body: { name, body, tag, wa_account_id: account?.id } });
      if (start) await api(orgPath(`/campaigns/${c.id}/launch`), { method: "POST" });
      return start;
    },
    onSuccess: async (started) => {
      await Promise.all([qc.invalidateQueries({ queryKey: ["campaigns"] }), qc.invalidateQueries({ queryKey: ["credits"] })]);
      toast.success(started ? "Campaign started" : "Saved as draft");
      navigate({ to: "/campaigns" });
    },
    onError: (e) => toast.error((e as Error).message),
  });

  const canNext = [audience.length > 0 && name.trim().length > 0, body.trim().length > 0, !!account && !short][step];

  return (
    <div className="mx-auto max-w-3xl">
      <PageHeader title="New campaign" description="Three quick steps. Nothing is sent until you press Start." />
      <ol className="mb-6 flex gap-2" aria-label="Steps">
        {steps.map((s, i) => (
          <li key={s} aria-current={i === step ? "step" : undefined} className={cn("flex flex-1 items-center gap-2 border-b-2 pb-2 text-sm", i === step ? "border-brand font-medium" : "border-border text-muted-foreground")}>
            <span className={cn("flex size-5 items-center justify-center rounded-full border text-xs", i < step && "border-brand bg-brand text-brand-foreground")}>
              {i < step ? <Check className="size-3" /> : i + 1}
            </span>
            {s}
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
          <fieldset className="space-y-2">
            <legend className="mb-1 text-sm font-medium">Send to</legend>
            {[{ id: null, label: "Everyone", n: all.length }, ...tags.map(([t, n]) => ({ id: t, label: t, n }))].map((o) => (
              <label key={o.id ?? "all"} className={cn("flex cursor-pointer items-center gap-3 rounded-md border p-3 text-sm transition-colors hover:bg-accent/50", tag === o.id && "border-brand bg-accent")}>
                <input type="radio" name="aud" checked={tag === o.id} onChange={() => setTag(o.id)} className="accent-[var(--brand)]" />
                <span className="flex-1">{o.label}</span>
                <span className="tabular text-muted-foreground">{formatNumber(o.n)} people</span>
              </label>
            ))}
            {all.length === 0 ? <p className="text-sm text-muted-foreground">You have no contacts yet. <Link to="/contacts" className="underline underline-offset-4">Upload some first.</Link></p> : null}
            <p className="text-sm text-muted-foreground">People who asked to stop are left out automatically.</p>
          </fieldset>
        </section>
      ) : null}

      {step === 1 ? (
        <section className="grid gap-6 md:grid-cols-2" aria-label="Message">
          <div className="space-y-5">
            {(templates.data?.items.length ?? 0) > 0 ? (
              <div className="space-y-2">
                <Label>Start from a saved message</Label>
                <div className="flex flex-wrap gap-1.5">
                  {templates.data?.items.map((t) => (
                    <Button key={t.id} type="button" size="sm" variant="outline" onClick={() => setBody(t.body)}>{t.name}</Button>
                  ))}
                </div>
              </div>
            ) : null}
            <div className="space-y-2">
              <Label htmlFor="body">Message</Label>
              <Textarea id="body" rows={8} value={body} onChange={(e) => setBody(e.target.value)} />
            </div>
            <div className="flex flex-wrap gap-1.5">
              {["{name:there}", "{city}", "{Hi|Hello|Namaste}"].map((v) => (
                <Button key={v} type="button" size="sm" variant="secondary" onClick={() => setBody((b) => b + v)}>{v}</Button>
              ))}
            </div>
            <p className="text-sm text-muted-foreground">Use {"{name:there}"} to add their name (or "there" if we do not have it). Wording like {"{Hi|Hello}"} varies the message so it does not look copied.</p>
          </div>
          <div>
            <p className="mb-1.5 text-sm font-medium">What Asha will see</p>
            <div className="rounded-lg bg-muted/60 p-4">
              <div className="ml-auto w-fit max-w-full rounded-lg bg-brand/15 px-3 py-2 text-sm"><p className="whitespace-pre-wrap break-words">{preview(body) || "Your message appears here."}</p></div>
            </div>
          </div>
        </section>
      ) : null}

      {step === 2 ? (
        <section className="space-y-6" aria-label="Review">
          <div className="space-y-2">
            <Label htmlFor="acct">Send from</Label>
            {usable.length === 0 ? (
              <p className="text-sm text-destructive" role="alert">You have no connected WhatsApp number. <Link to="/settings" className="underline underline-offset-4">Connect one in Settings.</Link></p>
            ) : (
              <select id="acct" value={account?.id} onChange={(e) => setAccountId(e.target.value)} className="h-10 w-full rounded-md border bg-background px-3 text-sm text-foreground">
                {usable.map((a) => <option key={a.id} value={a.id}>{a.display_name ?? "WhatsApp"} {a.phone_e164 ? `· ${a.phone_e164}` : ""}</option>)}
              </select>
            )}
          </div>
          <dl className="divide-y rounded-lg border text-sm">
            <Row k="Campaign" v={name} />
            <Row k="Sending to" v={`${formatNumber(audience.length)} people${tag ? ` tagged "${tag}"` : ""}`} />
            <Row k="Speed" v={account ? { safe: "Safe: one message every 20–60 seconds", normal: "Normal: every 10–30 seconds", fast: "Fast: every 5–15 seconds" }[account.speed_preset] : "—"} />
            <Row k="Estimated cost" v={`${formatPaise(cost)} (about ${formatPaise(perMessage)} per message)`} />
            <Row k="Your credits" v={credits.data ? formatPaise(credits.data.available_paise) : "…"} />
          </dl>
          {short ? <p role="alert" className="text-sm text-destructive">You need about {formatPaise(cost - (credits.data?.available_paise ?? 0))} more credits to send this. <Link to="/settings/billing" className="underline underline-offset-4">Add credits</Link></p> : null}
          <p className="text-sm text-muted-foreground">WhatsApp can block numbers that send too much too fast. We pace messages and cap each day to protect yours.</p>
        </section>
      ) : null}

      <div className="mt-8 flex items-center justify-between">
        <Button variant="ghost" onClick={() => (step === 0 ? navigate({ to: "/campaigns" }) : setStep(step - 1))}>{step === 0 ? "Cancel" : "Back"}</Button>
        {step < 2 ? (
          <Button variant="brand" disabled={!canNext} onClick={() => setStep(step + 1)}>Next</Button>
        ) : (
          <div className="flex gap-2">
            <Button variant="outline" disabled={!account || create.isPending} onClick={() => create.mutate(false)}>Save draft</Button>
            <Button variant="brand" disabled={!canNext || create.isPending} onClick={() => create.mutate(true)}>Start sending</Button>
          </div>
        )}
      </div>
    </div>
  );
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex justify-between gap-4 px-4 py-2.5">
      <dt className="text-muted-foreground">{k}</dt>
      <dd className="text-right font-medium">{v}</dd>
    </div>
  );
}
