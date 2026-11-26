import { formatPaise } from "@/lib/format";

export function CostEstimate({ paise, note }: { paise: number; note?: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 rounded-md border bg-muted px-2.5 py-1 text-sm">
      <span className="text-muted-foreground">Estimated cost</span>
      <span className="tabular font-medium">{formatPaise(paise)}</span>
      {note ? <span className="text-muted-foreground">· {note}</span> : null}
    </span>
  );
}
