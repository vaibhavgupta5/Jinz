import { useConfirm } from "@/components/app/confirm";
import { useEffect, useState } from "react";
import { Link } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { AvatarInitial } from "@/components/app/avatar-initial";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { api, orgPath, sourceLabel, type ContactDetail } from "@/lib/api";
import { formatIST } from "@/lib/format";

const consentTone: Record<string, Tone> = { opted_in: "success", opted_out: "danger", unknown: "neutral" };
const who = (m: ContactDetail["messages"][number]) =>
  m.direction === "in" ? "They wrote" : m.sent_by === "campaign" ? `Campaign${m.campaign ? `: ${m.campaign}` : ""}` : m.sent_by === "automation" ? "Automation" : "Your team";

export function ContactSheet({ id, onClose }: { id: string | null; onClose: () => void }) {
  const ask = useConfirm();
  const qc = useQueryClient();
  const detail = useQuery({
    queryKey: ["contact", id],
    queryFn: () => api<ContactDetail>(orgPath(`/contacts/${id}`)),
    enabled: !!id,
    staleTime: 0,
  });
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [tags, setTags] = useState("");
  const c = detail.data?.contact;
  useEffect(() => {
    if (c) { setName(c.name ?? ""); setEmail(c.email ?? ""); setTags(c.tags.join(", ")); }
  }, [c?.id, c?.name, c?.email, c?.tags.join(",")]); // eslint-disable-line react-hooks/exhaustive-deps

  const refresh = () => { qc.invalidateQueries({ queryKey: ["contact", id] }); qc.invalidateQueries({ queryKey: ["contacts"] }); };
  const save = useMutation({
    mutationFn: () => api(orgPath(`/contacts/${id}`), { method: "PATCH", body: { name, email, tags: tags.split(",").map((t) => t.trim()).filter(Boolean) } }),
    onSuccess: () => { toast.success("Saved"); refresh(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const consent = useMutation({
    mutationFn: (value: string) => api(orgPath(`/contacts/${id}/consent`), { method: "PUT", body: { channel: "wa", value } }),
    onSuccess: refresh,
    onError: (e) => toast.error((e as Error).message),
  });
  const remove = useMutation({
    mutationFn: () => api(orgPath(`/contacts/${id}`), { method: "DELETE" }),
    onSuccess: () => { toast.success("Contact deleted"); qc.invalidateQueries({ queryKey: ["contacts"] }); qc.invalidateQueries({ queryKey: ["report"] }); onClose(); },
    onError: (e) => toast.error((e as Error).message),
  });
  const d = detail.data;

  return (
    <Sheet open={!!id} onOpenChange={(o) => { if (!o) onClose(); }}>
      <SheetContent className="w-full gap-0 overflow-y-auto sm:max-w-md">
        <SheetHeader className="border-b p-6">
          <div className="flex items-center gap-3">
            <AvatarInitial name={c?.name ?? c?.phone_e164 ?? "?"} className="size-11 text-base" />
            <div className="min-w-0">
              <SheetTitle className="truncate">{c?.name ?? c?.phone_e164 ?? "Contact"}</SheetTitle>
              <SheetDescription className="tabular">{c?.phone_e164} · {c ? sourceLabel(c.source) : ""}</SheetDescription>
            </div>
          </div>
        </SheetHeader>
        {detail.isError ? <p role="alert" className="p-6 text-sm text-destructive">{(detail.error as Error).message}</p> : null}
        {!d ? <p className="p-6 text-sm text-muted-foreground">Loading…</p> : (
          <div className="space-y-8 p-6">
            <form className="space-y-5" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
              <div className="space-y-2"><Label htmlFor="cn">Name</Label><Input id="cn" value={name} onChange={(e) => setName(e.target.value)} /></div>
              <div className="space-y-2"><Label htmlFor="ce">Email</Label><Input id="ce" type="email" value={email} onChange={(e) => setEmail(e.target.value)} /></div>
              <div className="space-y-2"><Label htmlFor="ct">Tags</Label><Input id="ct" value={tags} onChange={(e) => setTags(e.target.value)} placeholder="vip, diwali" /><p className="text-xs text-muted-foreground">Separate with commas.</p></div>
              <Button type="submit" variant="brand" disabled={save.isPending}>Save changes</Button>
            </form>

            <section className="space-y-3" aria-labelledby="perm">
              <h3 id="perm" className="text-sm font-semibold">WhatsApp permission</h3>
              <div className="flex items-center justify-between gap-3">
                <StatusBadge tone={consentTone[d.contact.wa_consent]} label={{ opted_in: "Agreed to messages", opted_out: "Opted out", unknown: "Not recorded" }[d.contact.wa_consent]} />
                <select aria-label="Change permission" value={d.contact.wa_consent} onChange={(e) => consent.mutate(e.target.value)} className="h-10 rounded-md border bg-background px-2 text-sm text-foreground">
                  <option value="opted_in">Agreed to messages</option><option value="unknown">Not recorded</option><option value="opted_out">Opted out</option>
                </select>
              </div>
            </section>

            {Object.keys(d.contact.fields).length > 0 ? (
              <section className="space-y-3" aria-labelledby="extra">
                <h3 id="extra" className="text-sm font-semibold">Extra details</h3>
                <dl className="divide-y rounded-lg border text-sm">
                  {Object.entries(d.contact.fields).map(([k, v]) => <div key={k} className="flex justify-between gap-4 px-3 py-2"><dt className="text-muted-foreground">{k}</dt><dd className="text-right">{v}</dd></div>)}
                </dl>
              </section>
            ) : null}

            <section className="space-y-3" aria-labelledby="camps">
              <h3 id="camps" className="text-sm font-semibold">Campaigns</h3>
              {d.campaigns.length === 0 ? <p className="text-sm text-muted-foreground">Not part of any campaign yet.</p> : (
                <ul className="divide-y rounded-lg border text-sm">
                  {d.campaigns.map((x) => (
                    <li key={x.id} className="flex items-center justify-between gap-3 px-3 py-2">
                      <Link to="/campaigns/$id" params={{ id: x.id }} className="underline-offset-4 hover:underline">{x.name}</Link>
                      <span className="text-muted-foreground">{x.status === "sent" ? "Sent" : x.status === "failed" ? `Failed${x.error ? `: ${x.error}` : ""}` : x.status === "pending" ? "Waiting" : "Skipped"}</span>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <section className="space-y-3" aria-labelledby="hist">
              <div className="flex items-center justify-between"><h3 id="hist" className="text-sm font-semibold">Messages</h3>{d.conversations.length > 0 ? <Link to="/inbox" className="text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline">Open inbox</Link> : null}</div>
              {d.messages.length === 0 ? <p className="text-sm text-muted-foreground">No messages yet.</p> : (
                <ul className="space-y-3">
                  {d.messages.map((m, i) => (
                    <li key={i} className="text-sm">
                      <p className="text-xs text-muted-foreground"><span className="font-medium text-foreground">{who(m)}</span> · <span className="tabular">{formatIST(m.at)}</span>{m.direction === "out" && m.status === "failed" ? " · Failed" : ""}</p>
                      <p className="mt-0.5 whitespace-pre-wrap break-words">{m.body}</p>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <div className="border-t pt-6">
              <Button variant="ghost" className="text-destructive hover:text-destructive" onClick={() => ask("Their chats and notes are deleted too. This cannot be undone.", { title: "Delete this contact?", confirmLabel: "Delete contact" }).then((ok) => ok && remove.mutate())}>Delete contact</Button>
            </div>
          </div>
        )}
      </SheetContent>
    </Sheet>
  );
}
