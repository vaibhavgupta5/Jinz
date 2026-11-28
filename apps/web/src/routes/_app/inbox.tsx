import { useEffect, useMemo, useRef, useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, CheckCheck, Clock, Inbox as InboxIcon, Send, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import { AvatarInitial } from "@/components/app/avatar-initial";
import { StatusBadge } from "@/components/app/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { api, orgPath, q, sourceLabel, timeAgo, type Conversation, type Message } from "@/lib/api";
import { formatIST, maskPhone } from "@/lib/format";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/_app/inbox")({ component: InboxPage });

function nameOf(c: Conversation) {
  return c.contact_name ?? c.phone_e164;
}

function InboxPage() {
  const [tab, setTab] = useState<"open" | "closed">("open");
  const [selected, setSelected] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const list = useQuery({
    queryKey: ["conversations", tab],
    queryFn: () => api<{ conversations: Conversation[] }>(orgPath(`/conversations?status=${tab}`)),
    refetchInterval: 3000,
  });
  const rows = useMemo(() => {
    const all = list.data?.conversations ?? [];
    const s = search.trim().toLowerCase();
    return s ? all.filter((c) => nameOf(c).toLowerCase().includes(s) || c.phone_e164.includes(s)) : all;
  }, [list.data, search]);
  const current = rows.find((c) => c.id === selected) ?? null;

  return (
    <div className="flex h-[calc(100svh-3.5rem-3rem)] min-h-96 flex-col md:h-[calc(100svh-3.5rem-4rem)]">
      <h1 className="sr-only">Inbox</h1>
      <div className="grid min-h-0 flex-1 grid-rows-[minmax(0,1fr)] overflow-hidden rounded-lg border bg-card md:grid-cols-[20rem_minmax(0,1fr)]">
        <aside className={cn("flex min-h-0 min-w-0 flex-col overflow-hidden border-r", current && "max-md:hidden")} aria-label="Conversations">
          <div className="space-y-2 border-b p-3">
            <div className="flex gap-1 rounded-md bg-muted p-0.5 text-sm" role="tablist">
              {(["open", "closed"] as const).map((t) => (
                <button
                  key={t}
                  role="tab"
                  aria-selected={tab === t}
                  onClick={() => { setTab(t); setSelected(null); }}
                  className={cn("flex-1 rounded px-2 py-1 capitalize transition-colors", tab === t ? "bg-background font-medium shadow-sm" : "text-muted-foreground hover:text-foreground")}
                >
                  {t === "open" ? "Open" : "Closed"}
                </button>
              ))}
            </div>
            <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search name or number…" aria-label="Search conversations" autoComplete="off" type="search" />
          </div>
          <ul className="min-h-0 flex-1 divide-y overflow-y-auto">
            {rows.map((c) => (
              <li key={c.id}>
                <button
                  onClick={() => setSelected(c.id)}
                  aria-current={selected === c.id ? "true" : undefined}
                  className={cn("flex w-full items-start gap-3 px-3 py-3 text-left transition-colors hover:bg-accent/60 focus-visible:bg-accent/60", selected === c.id && "bg-accent")}
                >
                  <AvatarInitial name={nameOf(c)} className="mt-0.5" />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-baseline justify-between gap-2">
                      <span className={cn("truncate text-sm", c.unread_count > 0 ? "font-semibold" : "font-medium")}>{nameOf(c)}</span>
                      <span className="tabular shrink-0 text-xs text-muted-foreground">{timeAgo(c.last_message_at)}</span>
                    </span>
                    <span className="mt-0.5 flex items-center justify-between gap-2">
                      <span className={cn("truncate text-sm", c.unread_count > 0 ? "text-foreground" : "text-muted-foreground")}>{c.preview ?? "No messages yet"}</span>
                      {c.unread_count > 0 ? (
                        <span className="tabular flex min-w-5 shrink-0 items-center justify-center rounded-full bg-brand px-1.5 text-xs font-medium text-brand-foreground" aria-label={`${c.unread_count} unread`}>
                          {c.unread_count}
                        </span>
                      ) : null}
                    </span>
                    <span className="mt-1 block truncate text-xs text-muted-foreground">{c.account_name ?? "WhatsApp"} · {sourceLabel(c.contact_source)}</span>
                  </span>
                </button>
              </li>
            ))}
            {rows.length === 0 && !list.isLoading ? (
              <li className="p-6 text-center text-sm text-muted-foreground">
                {tab === "open" ? "No chats yet. When people you have messaged through a campaign or automation reply, they show up here." : "No closed chats yet."}
              </li>
            ) : null}
          </ul>
        </aside>
        <section className={cn("min-h-0 min-w-0 overflow-hidden xl:grid xl:grid-cols-[minmax(0,1fr)_17rem] xl:grid-rows-[minmax(0,1fr)]", !current && "max-md:hidden")} aria-label="Chat">
          {current ? (
            <>
              <Thread key={current.id} conv={current} onBack={() => setSelected(null)} />
              <Details key={`d-${current.id}`} conv={current} />
            </>
          ) : (
            <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center xl:col-span-2">
              <InboxIcon className="size-8 text-muted-foreground/60" aria-hidden />
              <p className="text-sm font-medium">Pick a chat</p>
              <p className="max-w-xs text-sm text-muted-foreground">Choose a conversation on the left to read it and reply.</p>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}

function Tick({ status }: { status: string }) {
  if (status === "queued") return <Clock className="size-3" aria-label="Sending" />;
  if (status === "failed") return <TriangleAlert className="size-3 text-destructive" aria-label="Failed" />;
  if (status === "sent") return <Check className="size-3" aria-label="Sent" />;
  return <CheckCheck className={cn("size-3", status === "read" && "text-info")} aria-label={status} />;
}

function Thread({ conv, onBack }: { conv: Conversation; onBack: () => void }) {
  const qc = useQueryClient();
  const [text, setText] = useState("");
  const scroller = useRef<HTMLDivElement>(null);
  const msgs = useQuery({
    queryKey: ["messages", conv.id],
    queryFn: () => api<{ messages: Message[] }>(orgPath(`/conversations/${conv.id}/messages`)),
    refetchInterval: 3000,
  });
  const quick = useQuery(q.quick());
  const messages = msgs.data?.messages ?? [];
  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages.length]);

  const send = useMutation({
    mutationFn: () => api(orgPath(`/conversations/${conv.id}/messages`), { method: "POST", body: { body: text } }),
    onSuccess: () => { setText(""); qc.invalidateQueries({ queryKey: ["messages", conv.id] }); qc.invalidateQueries({ queryKey: ["conversations"] }); },
    onError: (e) => toast.error((e as Error).message),
  });
  const close = useMutation({
    mutationFn: () => api(orgPath(`/conversations/${conv.id}`), { method: "PATCH", body: { status: conv.status === "open" ? "closed" : "open" } }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["conversations"] }),
  });

  const slash = text.startsWith("/") ? (quick.data?.items ?? []).filter((i) => i.name.toLowerCase().startsWith(text.toLowerCase())) : [];
  const optedOut = conv.wa_consent === "opted_out";

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col">
      <header className="flex items-center gap-3 border-b px-4 py-2.5">
        <Button variant="ghost" size="sm" className="md:hidden" onClick={onBack}>Back</Button>
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-sm font-semibold">{nameOf(conv)}</h2>
          <p className="tabular text-xs text-muted-foreground">{maskPhone(conv.phone_e164)}</p>
        </div>
        <Button variant="outline" size="sm" onClick={() => close.mutate()}>{conv.status === "open" ? "Close chat" : "Reopen"}</Button>
      </header>
      <div ref={scroller} role="log" aria-live="polite" aria-label="Messages" className="min-h-0 flex-1 space-y-2 overflow-y-auto overscroll-contain bg-muted/40 p-4">
        {messages.map((m) => (
          <div key={m.id} className={cn("flex", m.direction === "out" ? "justify-end" : "justify-start")}>
            <div className={cn("max-w-[75%] rounded-lg px-3 py-2 text-sm", m.direction === "out" ? "bg-brand/15" : "border bg-background")}>
              <p className="whitespace-pre-wrap break-words">{m.body}</p>
              <p className="mt-1 flex items-center justify-end gap-1 text-xs text-muted-foreground">
                {m.direction === "out" ? (m.sent_by === "campaign" ? "Campaign · " : m.sent_by === "automation" ? "Automation · " : "Your team · ") : ""}
                <span className="tabular">{formatIST(m.created_at)}</span>
                {m.direction === "out" ? <Tick status={m.status} /> : null}
              </p>
            </div>
          </div>
        ))}
      </div>
      <footer className="border-t p-3">
        {optedOut ? (
          <p role="status" className="rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground">
            This person asked not to be messaged, so replying is turned off.
          </p>
        ) : (
          <form onSubmit={(e) => { e.preventDefault(); if (text.trim()) send.mutate(); }} className="relative flex items-end gap-2">
            {slash.length > 0 ? (
              <ul className="absolute bottom-full left-0 mb-1 w-full max-w-sm overflow-hidden rounded-md border bg-popover shadow-md">
                {slash.map((s) => (
                  <li key={s.id}>
                    <button type="button" className="block w-full px-3 py-2 text-left text-sm hover:bg-accent" onClick={() => setText(s.body)}>
                      <span className="font-medium">{s.name}</span>
                      <span className="block truncate text-muted-foreground">{s.body}</span>
                    </button>
                  </li>
                ))}
              </ul>
            ) : null}
            <Textarea
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); if (text.trim()) send.mutate(); } }}
              placeholder="Write a reply. Type / for saved replies."
              aria-label="Reply"
              rows={2}
              className="min-h-0 resize-none"
            />
            <Button type="submit" variant="brand" disabled={!text.trim() || send.isPending} aria-label="Send reply"><Send /> Send</Button>
          </form>
        )}
      </footer>
    </div>
  );
}

function Details({ conv }: { conv: Conversation }) {
  const qc = useQueryClient();
  const [note, setNote] = useState("");
  const notes = useQuery({
    queryKey: ["notes", conv.contact_id],
    queryFn: () => api<{ notes: { id: string; body: string; created_at: string }[] }>(orgPath(`/contacts/${conv.contact_id}/notes`)),
  });
  const add = useMutation({
    mutationFn: () => api(orgPath(`/contacts/${conv.contact_id}/notes`), { method: "POST", body: { body: note } }),
    onSuccess: () => { setNote(""); qc.invalidateQueries({ queryKey: ["notes", conv.contact_id] }); },
    onError: (e) => toast.error((e as Error).message),
  });
  const consent = { opted_in: { tone: "success", label: "Agreed to messages" }, opted_out: { tone: "danger", label: "Opted out" }, unknown: { tone: "neutral", label: "Permission not recorded" } } as const;
  return (
    <aside aria-label="Contact details" className="hidden min-h-0 flex-col overflow-y-auto border-l xl:flex">
      <div className="flex flex-col items-center gap-2 border-b px-4 py-6 text-center">
        <AvatarInitial name={nameOf(conv)} className="size-14 text-lg" />
        <div>
          <p className="text-sm font-semibold">{nameOf(conv)}</p>
          <p className="tabular text-sm text-muted-foreground">{maskPhone(conv.phone_e164)}</p>
        </div>
        <StatusBadge {...consent[conv.wa_consent]} />
      </div>
      <dl className="divide-y border-b text-sm">
        <div className="flex justify-between gap-3 px-4 py-2.5"><dt className="text-muted-foreground">Chatting on</dt><dd className="text-right font-medium">{conv.account_name ?? "WhatsApp"}</dd></div>
        <div className="flex justify-between gap-3 px-4 py-2.5"><dt className="text-muted-foreground">Came from</dt><dd className="text-right font-medium">{sourceLabel(conv.contact_source)}</dd></div>
        <div className="flex justify-between gap-3 px-4 py-2.5"><dt className="text-muted-foreground">Tags</dt><dd className="text-right">{conv.tags.length ? conv.tags.join(", ") : "—"}</dd></div>
      </dl>
      <div className="flex flex-1 flex-col gap-3 p-4">
        <h3 className="text-sm font-semibold">Private notes</h3>
        <p className="-mt-2 text-xs text-muted-foreground">Only your team sees these.</p>
        <form onSubmit={(e) => { e.preventDefault(); if (note.trim()) add.mutate(); }} className="space-y-2">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} rows={2} placeholder="Add a note…" aria-label="Add a note" className="resize-none" />
          <Button type="submit" size="sm" variant="outline" disabled={!note.trim() || add.isPending}>Save note</Button>
        </form>
        <ul className="space-y-2">
          {(notes.data?.notes ?? []).map((n) => (
            <li key={n.id} className="rounded-md bg-muted/60 px-3 py-2 text-sm">
              <p className="whitespace-pre-wrap break-words">{n.body}</p>
              <p className="tabular mt-1 text-xs text-muted-foreground">{formatIST(n.created_at)}</p>
            </li>
          ))}
        </ul>
      </div>
    </aside>
  );
}
