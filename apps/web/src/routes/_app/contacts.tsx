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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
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
              <TableRow key={c.id}>
                <TableCell>
                  <span className="flex items-center gap-3">
                    <AvatarInitial name={c.name ?? c.phone_e164} />
                    <span className="font-medium">{c.name ?? <span className="text-muted-foreground">No name</span>}</span>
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
    </>
  );
}

function ImportDialog() {
  const qc = useQueryClient();
  const [csv, setCsv] = useState("");
  const [fileName, setFileName] = useState("");
  const [tag, setTag] = useState("");
  const [optedIn, setOptedIn] = useState(false);
  const [result, setResult] = useState<ImportResult | null>(null);
  const run = useMutation({
    mutationFn: () => api<ImportResult>(orgPath("/contacts/import"), { method: "POST", body: { csv, tag: tag || null, wa_opted_in: optedIn } }),
    onSuccess: (r) => {
      setResult(r);
      toast.success(`${r.created} added, ${r.updated} updated`);
      qc.invalidateQueries({ queryKey: ["contacts"] });
      qc.invalidateQueries({ queryKey: ["report"] });
    },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog onOpenChange={(o) => { if (!o) { setResult(null); setCsv(""); setFileName(""); } }}>
      <DialogTrigger asChild>
        <Button variant="brand"><Upload /> Upload contacts</Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Upload contacts</DialogTitle>
          <DialogDescription>Choose a CSV file. It needs a column named phone or mobile. Other columns like name, email and tags are picked up too.</DialogDescription>
        </DialogHeader>
        <div className="space-y-4">
          <div className="space-y-1.5">
            <Label htmlFor="csvfile">CSV file</Label>
            <Input id="csvfile" type="file" accept=".csv,text/csv" onChange={async (e) => { const f = e.target.files?.[0]; setFileName(f?.name ?? ""); setCsv((await f?.text()) ?? ""); setResult(null); }} />
            {fileName ? <p className="text-xs text-muted-foreground">{fileName}</p> : null}
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="tag">Tag everyone with (optional)</Label>
            <Input id="tag" value={tag} onChange={(e) => setTag(e.target.value)} placeholder="Diwali leads" />
          </div>
          <label className="flex items-start gap-2.5 rounded-md border p-3 text-sm">
            <Checkbox checked={optedIn} onCheckedChange={(v) => setOptedIn(v === true)} className="mt-0.5" />
            <span>These people agreed to get WhatsApp messages from me.</span>
          </label>
          {result ? (
            <p className="rounded-md bg-muted px-3 py-2 text-sm" role="status">
              {result.created} added, {result.updated} updated, {result.duplicates_in_file} repeated in the file
              {result.invalid.length ? `. ${result.invalid.length} skipped (first: row ${result.invalid[0].row}, ${result.invalid[0].reason.toLowerCase()})` : ""}.
            </p>
          ) : null}
          <Button variant="brand" className="w-full" disabled={!csv || run.isPending} onClick={() => run.mutate()}>
            {run.isPending ? "Uploading…" : "Upload"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
