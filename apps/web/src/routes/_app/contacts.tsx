import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Contact as ContactIcon, Upload } from "lucide-react";
import { toast } from "sonner";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";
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

function ContactsPage() {
  const [q, setQ] = useState("");
  const list = useQuery({
    queryKey: ["contacts", q],
    queryFn: () => api<{ contacts: Contact[] }>(orgPath(`/contacts?limit=100${q ? `&q=${encodeURIComponent(q)}` : ""}`)),
  });
  const rows = list.data?.contacts ?? [];

  return (
    <>
      <PageHeader title="Contacts" description="The people you talk to." actions={<ImportDialog />} />
      <Input
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder="Search by name, number or email…"
        aria-label="Search contacts" autoComplete="off" type="search"
        className="mb-4 max-w-sm"
      />
      {list.isError ? (
        <p role="alert" className="text-sm text-destructive">{(list.error as Error).message}</p>
      ) : rows.length === 0 && !list.isLoading ? (
        <EmptyState icon={ContactIcon} title="No contacts yet" description="Upload a CSV with a phone column to get started." />
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Phone</TableHead>
              <TableHead>Tags</TableHead>
              <TableHead>WhatsApp</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((c) => (
              <TableRow key={c.id}>
                <TableCell>{c.name ?? "—"}</TableCell>
                <TableCell className="tabular-nums">{c.phone_e164}</TableCell>
                <TableCell className="space-x-1">{c.tags.map((t) => <Badge key={t} variant="secondary">{t}</Badge>)}</TableCell>
                <TableCell>{{ opted_in: "Agreed", opted_out: "Opted out", unknown: "Not recorded" }[c.wa_consent]}</TableCell>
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
  const [tag, setTag] = useState("");
  const [optedIn, setOptedIn] = useState(false);
  const [result, setResult] = useState<ImportResult | null>(null);
  const run = useMutation({
    mutationFn: () => api<ImportResult>(orgPath("/contacts/import"), { method: "POST", body: { csv, tag: tag || null, wa_opted_in: optedIn } }),
    onSuccess: (r) => {
      setResult(r);
      toast.success(`${r.created} added, ${r.updated} updated`);
      qc.invalidateQueries({ queryKey: ["contacts"] });
    },
    onError: (e) => toast.error((e as Error).message),
  });
  return (
    <Dialog>
      <DialogTrigger asChild>
        <Button variant="brand"><Upload /> Upload contacts</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Upload contacts</DialogTitle>
          <DialogDescription>Choose a CSV file. It needs a column named phone or mobile.</DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          <Input type="file" accept=".csv,text/csv" aria-label="CSV file" onChange={async (e) => setCsv((await e.target.files?.[0]?.text()) ?? "")} />
          <div className="space-y-1">
            <Label htmlFor="tag">Add a tag to everyone (optional)</Label>
            <Input id="tag" value={tag} onChange={(e) => setTag(e.target.value)} placeholder="Diwali leads" />
          </div>
          <label className="flex items-start gap-2 text-sm">
            <Checkbox checked={optedIn} onCheckedChange={(v) => setOptedIn(v === true)} />
            <span>These people agreed to receive WhatsApp messages from me.</span>
          </label>
          {result ? (
            <p className="text-sm text-muted-foreground" role="status">
              {result.created} added, {result.updated} updated, {result.duplicates_in_file} repeated in the file
              {result.invalid.length ? `, ${result.invalid.length} skipped (first: row ${result.invalid[0].row}, ${result.invalid[0].reason})` : ""}.
            </p>
          ) : null}
          <Button variant="brand" disabled={!csv || run.isPending} onClick={() => run.mutate()}>
            {run.isPending ? "Uploading…" : "Upload"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
