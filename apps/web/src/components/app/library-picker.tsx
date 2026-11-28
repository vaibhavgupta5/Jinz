import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { BookmarkPlus, Library, Search } from "lucide-react";
import { Link } from "@tanstack/react-router";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, orgPath, q } from "@/lib/api";

/** Pick a message from the Library. Always visible, so nobody has to guess it exists. */
export function LibraryPicker({ onPick }: { onPick: (body: string) => void }) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const list = useQuery({ ...q.templates(), enabled: open });
  const items = (list.data?.items ?? []).filter((t) => `${t.name} ${t.body}`.toLowerCase().includes(search.trim().toLowerCase()));
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) setSearch(""); }}>
      <DialogTrigger asChild>
        <Button type="button" variant="outline" size="sm"><Library /> Saved messages</Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Saved messages</DialogTitle>
          <DialogDescription>Pick one to use as your message. You can still change it afterwards.</DialogDescription>
        </DialogHeader>
        {(list.data?.items.length ?? 0) > 4 ? (
          <div className="relative">
            <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
            <Input type="search" autoComplete="off" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search your saved messages…" aria-label="Search saved messages" className="pl-9" />
          </div>
        ) : null}
        {list.isLoading ? <p className="text-sm text-muted-foreground">Loading…</p> : items.length === 0 ? (
          <div className="rounded-lg border border-dashed px-6 py-10 text-center">
            <p className="text-sm font-medium">{(list.data?.items.length ?? 0) === 0 ? "No saved messages yet" : "Nothing matches that"}</p>
            <p className="mx-auto mt-1 max-w-sm text-sm text-muted-foreground">{(list.data?.items.length ?? 0) === 0 ? "Write your message, then press “Save to library” to keep it for next time. You can also add them in the Library." : "Try a different word."}</p>
            {(list.data?.items.length ?? 0) === 0 ? <Button asChild variant="outline" size="sm" className="mt-4"><Link to="/library">Open the Library</Link></Button> : null}
          </div>
        ) : (
          <ul className="max-h-[22rem] space-y-2 overflow-y-auto pr-1">
            {items.map((t) => (
              <li key={t.id}>
                <button type="button" onClick={() => { onPick(t.body); setOpen(false); }} className="group w-full rounded-lg border p-4 text-left transition-colors hover:border-brand hover:bg-accent/50 focus-visible:border-brand">
                  <span className="flex items-center justify-between gap-3"><span className="text-sm font-medium">{t.name}</span><span className="text-xs text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">Use this</span></span>
                  <span className="mt-1 line-clamp-3 whitespace-pre-wrap break-words text-sm text-muted-foreground">{t.body}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** Keep the message in the Library for next time. */
export function SaveToLibrary({ body }: { body: string }) {
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const save = useMutation({
    mutationFn: () => api(orgPath("/templates"), { method: "POST", body: { name, body } }),
    onSuccess: () => { toast.success("Saved to your library"); qc.invalidateQueries({ queryKey: ["templates"] }); setOpen(false); setName(""); },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button type="button" variant="ghost" size="sm" disabled={!body.trim()}><BookmarkPlus /> Save to library</Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Save to library</DialogTitle>
          <DialogDescription>Give it a name you will recognise, like “Diwali offer”.</DialogDescription>
        </DialogHeader>
        <form className="grid gap-5" onSubmit={(e) => { e.preventDefault(); if (name.trim()) save.mutate(); }}>
          <div className="space-y-2"><Label htmlFor="tpl-name">Name</Label><Input id="tpl-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Diwali offer" autoFocus /></div>
          <p className="line-clamp-3 whitespace-pre-wrap break-words rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground">{body}</p>
          <Button type="submit" variant="brand" disabled={!name.trim() || save.isPending}>{save.isPending ? "Saving…" : "Save"}</Button>
        </form>
      </DialogContent>
    </Dialog>
  );
}
