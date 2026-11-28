import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Contact as ContactIcon, Upload } from "lucide-react";
import { toast } from "sonner";
import { AvatarInitial } from "@/components/app/avatar-initial";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
import { StatusBadge, type Tone } from "@/components/app/status-badge";
import { Toolbar } from "@/components/app/toolbar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { ContactSheet } from "@/components/app/contact-sheet";
import { Download } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, orgPath, type Contact } from "@/lib/api";

export const Route = createFileRoute("/_app/contacts")({ component: ContactsPage });

type ImportResult = { created: number; updated: number; duplicates_in_file: number; invalid: { row: number; reason: string }[] };
const consent: Record<Contact["wa_consent"], { tone: Tone; label: string }> = {
  opted_in: { tone: "success", label: "Agreed" },
  opted_out: { tone: "danger", label: "Opted out" },
  unknown: { tone: "neutral", label: "Not recorded" },
};

function ContactsPage() {
  const [q, setQ] = useState("");
  const list = useQuery({
    queryKey: ["contacts", q],
    queryFn: () => api<{ contacts: Contact[] }>(orgPath(`/contacts?limit=100${q ? `&q=${encodeURIComponent(q)}` : ""}`)),
  });
  const [openId, setOpenId] = useState<string | null>(null);
  const rows = list.data?.contacts ?? [];
  const searching = q.trim().length > 0;

  return (
    <>
      <PageHeader title="Contacts" description="Everyone you talk to, with their tags and whether they agreed to get messages." actions={<ImportDialog />} />
      {rows.length > 0 || searching ? <Toolbar value={q} onChange={setQ} label="Search contacts" placeholder="Search name, number or email…" /> : null}
      {list.isError ? (
        <p role="alert" className="text-sm text-destructive">{(list.error as Error).message}</p>
      ) : rows.length === 0 && !list.isLoading ? (
        searching ? (
          <EmptyState icon={ContactIcon} title="No one matches that" description="Try a different name or number." />
        ) : (
          <EmptyState icon={ContactIcon} title="No contacts yet" description="Upload a spreadsheet (CSV) with a phone column. We tidy the numbers and skip repeats." action={<ImportDialog />} />
        )
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Phone</TableHead>
              <TableHead>Tags</TableHead>
              <TableHead>WhatsApp permission</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((c) => (
              <TableRow key={c.id} className="cursor-pointer" onClick={() => setOpenId(c.id)}>
                <TableCell>
                  <span className="flex items-center gap-3">
                    <AvatarInitial name={c.name ?? c.phone_e164} />
                    <button type="button" onClick={(e) => { e.stopPropagation(); setOpenId(c.id); }} className="text-left font-medium underline-offset-4 hover:underline">{c.name ?? <span className="text-muted-foreground">No name</span>}</button>
                  </span>
                </TableCell>
                <TableCell className="tabular text-muted-foreground">{c.phone_e164}</TableCell>
                <TableCell>
                  <span className="flex flex-wrap gap-1">{c.tags.length ? c.tags.map((t) => <Badge key={t} variant="secondary" className="font-normal">{t}</Badge>) : <span className="text-muted-foreground">—</span>}</span>
                </TableCell>
                <TableCell><StatusBadge {...consent[c.wa_consent]} /></TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      <ContactSheet id={openId} onClose={() => setOpenId(null)} />
    </>
  );
}

const fields: { name: string; need: "Required" | "Optional"; example: string; note?: string }[] = [
  { name: "phone", need: "Required", example: "98765 43210", note: "Indian mobile number. +91 is added for you." },
  { name: "name", need: "Optional", example: "Asha Verma" },
  { name: "email", need: "Optional", example: "asha@example.com" },
  { name: "tags", need: "Optional", example: "vip;diwali", note: "Separate several tags with a semicolon." },
];
const SAMPLE = "phone (required),name (optional),email (optional),tags (optional; separate with ;),city (optional extra column)\n98765 43210,Asha Verma,asha@example.com,vip;diwali,Pune\n91234 56780,Rohit Mehta,,diwali,Delhi\n";

function downloadSample() {
  const url = URL.createObjectURL(new Blob([SAMPLE], { type: "text/csv" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = "jinz-contacts-sample.csv";
  a.click();
  URL.revokeObjectURL(url);
}

/** Pasted text may be just numbers (comma or line separated) or rows with a header. Both become CSV. */
export function pasteToCsv(text: string): { csv: string; count: number } {
  const t = text.trim();
  if (!t) return { csv: "", count: 0 };
  const first = t.split(/\r?\n/)[0];
  if (/[a-zA-Z]/.test(first)) {
    const lines = t.split(/\r?\n/).map((l) => l.replace(/\t/g, ","));
    return { csv: lines.join("\n"), count: Math.max(0, lines.filter((l) => l.trim()).length - 1) };
  }
  const nums = t.split(/[\n,;\t]+/).map((x) => x.trim()).filter(Boolean);
  return { csv: `phone\n${nums.join("\n")}`, count: nums.length };
}

function ImportDialog() {
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState<"file" | "paste">("file");
  const [fileCsv, setFileCsv] = useState("");
  const [fileName, setFileName] = useState("");
  const [pasted, setPasted] = useState("");
  const [tag, setTag] = useState("");
  const [optedIn, setOptedIn] = useState(false);
  const [result, setResult] = useState<ImportResult | null>(null);
  const paste = pasteToCsv(pasted);
  const csv = mode === "file" ? fileCsv : paste.csv;
  const run = useMutation({
    mutationFn: () => api<ImportResult>(orgPath("/contacts/import"), { method: "POST", body: { csv, tag: tag || null, wa_opted_in: optedIn } }),
    onSuccess: async (r) => {
      toast.success(`${r.created} added, ${r.updated} updated`);
      // Close when everything went in; stay open only to show rows that were skipped.
      if (r.invalid.length === 0) setOpen(false); else setResult(r);
      await Promise.all([qc.invalidateQueries({ queryKey: ["contacts"] }), qc.invalidateQueries({ queryKey: ["report"] })]);
    },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) { setTag(""); setOptedIn(false); setResult(null); setFileCsv(""); setFileName(""); setPasted(""); } }}>
      <DialogTrigger asChild>
        <Button variant="brand"><Upload /> Add contacts</Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Add contacts</DialogTitle>
          <DialogDescription>Upload a spreadsheet or paste a list. We tidy the numbers and skip repeats.</DialogDescription>
        </DialogHeader>

        <details className="group rounded-lg border bg-muted/30">
          <summary className="flex cursor-pointer list-none items-center justify-between gap-3 px-3 py-2.5 text-sm font-medium [&::-webkit-details-marker]:hidden">
            <span>Which columns can I include?</span>
            <span className="text-xs font-normal text-muted-foreground group-open:hidden">Show</span>
            <span className="hidden text-xs font-normal text-muted-foreground group-open:inline">Hide</span>
          </summary>
          <div className="space-y-3 border-t p-3">
          <div className="overflow-hidden rounded-lg border bg-background">
            <table className="w-full text-sm">
              <thead className="bg-muted/60 text-left text-xs text-muted-foreground">
                <tr><th className="px-3 py-2 font-medium">Column</th><th className="px-3 py-2 font-medium">Needed?</th><th className="px-3 py-2 font-medium">Example</th></tr>
              </thead>
              <tbody className="divide-y">
                {fields.map((f) => (
                  <tr key={f.name}>
                    <td className="px-3 py-2 align-top"><code className="font-mono text-xs">{f.name}</code>{f.note ? <span className="mt-0.5 block text-xs text-muted-foreground">{f.note}</span> : null}</td>
                    <td className="px-3 py-2 align-top"><StatusBadge tone={f.need === "Required" ? "danger" : "neutral"} label={f.need} /></td>
                    <td className="tabular px-3 py-2 align-top text-muted-foreground">{f.example}</td>
                  </tr>
                ))}
                <tr>
                  <td className="px-3 py-2 align-top"><span className="text-xs">Any other column</span><span className="mt-0.5 block text-xs text-muted-foreground">Like city or plan. Use it in messages as {"{city}"}.</span></td>
                  <td className="px-3 py-2 align-top"><StatusBadge tone="neutral" label="Optional" /></td>
                  <td className="px-3 py-2 align-top text-muted-foreground">Pune</td>
                </tr>
              </tbody>
            </table>
          </div>
          <Button type="button" variant="outline" size="sm" onClick={downloadSample}><Download /> Download sample file</Button>
          </div>
        </details>

        <Tabs value={mode} onValueChange={(v) => { setMode(v as "file" | "paste"); setResult(null); }}>
          <TabsList className="grid w-full grid-cols-2">
            <TabsTrigger value="file">Upload a file</TabsTrigger>
            <TabsTrigger value="paste">Paste a list</TabsTrigger>
          </TabsList>
          <TabsContent value="file" className="mt-4 space-y-2">
            <Label htmlFor="csvfile">CSV file</Label>
            <Input id="csvfile" type="file" accept=".csv,text/csv" onChange={async (e) => { const f = e.target.files?.[0]; setFileName(f?.name ?? ""); setFileCsv((await f?.text()) ?? ""); setResult(null); }} />
            {fileName ? <p className="text-xs text-muted-foreground">{fileName}</p> : null}
          </TabsContent>
          <TabsContent value="paste" className="mt-4 space-y-2">
            <Label htmlFor="paste">Paste numbers or rows</Label>
            <Textarea id="paste" rows={6} value={pasted} onChange={(e) => { setPasted(e.target.value); setResult(null); }} className="font-mono text-xs" placeholder={"Just numbers, separated by commas or new lines:\n98765 43210, 91234 56780\n\nOr rows with a header:\nphone,name,email,tags\n98765 43210,Asha,asha@example.com,vip;diwali"} />
            <p className="text-xs text-muted-foreground" aria-live="polite">{paste.count > 0 ? `${paste.count} ${paste.count === 1 ? "person" : "people"} found.` : "Nothing pasted yet."}</p>
          </TabsContent>
        </Tabs>

        <div className="space-y-2">
          <Label htmlFor="tag">Tag everyone with (optional)</Label>
          <Input id="tag" value={tag} onChange={(e) => setTag(e.target.value)} placeholder="Diwali leads" />
        </div>
        <label className="flex items-start gap-3 rounded-lg border bg-muted/30 p-3 text-sm">
          <Checkbox checked={optedIn} onCheckedChange={(v) => setOptedIn(v === true)} className="mt-0.5" />
          <span>These people agreed to get WhatsApp messages from me.</span>
        </label>
        {result ? (
          <div role="status" className="space-y-1 rounded-lg bg-muted px-3 py-2.5 text-sm">
            <p>{result.created} added, {result.updated} updated, {result.duplicates_in_file} repeated in your list.</p>
            {result.invalid.length ? (
              <>
                <p className="text-muted-foreground">{result.invalid.length} skipped:</p>
                <ul className="list-disc pl-5 text-muted-foreground">
                  {result.invalid.slice(0, 5).map((x) => <li key={x.row}>Row {x.row}: {x.reason}</li>)}
                  {result.invalid.length > 5 ? <li>and {result.invalid.length - 5} more</li> : null}
                </ul>
              </>
            ) : null}
          </div>
        ) : null}
        <DialogFooter>
          <DialogClose asChild><Button variant="outline">{result ? "Done" : "Cancel"}</Button></DialogClose>
          <Button variant="brand" disabled={!csv || run.isPending} onClick={() => run.mutate()}>
            {run.isPending ? "Adding…" : mode === "paste" && paste.count > 0 ? `Add ${paste.count} ${paste.count === 1 ? "person" : "people"}` : "Add contacts"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
