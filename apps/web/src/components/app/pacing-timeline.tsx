import { duration, plan, type Pacing } from "@/lib/pacing";
import { cn } from "@/lib/utils";

/**
 * The sending plan drawn to scale: green is sending, hatched is waiting.
 * It is the answer to "how long will this take and why is slow safer".
 */
export function PacingTimeline({ pacing, people }: { pacing: Pacing; people: number }) {
  const { segments, totalSecs } = plan(pacing, people);
  if (segments.length === 0) return null;
  const shown = segments.slice(0, 7);
  const hidden = segments.length - shown.length;
  const shownTotal = shown.reduce((t, s) => t + s.secs, 0) || 1;
  const finish = new Date(Date.now() + totalSecs * 1000);
  const finishText = new Intl.DateTimeFormat("en-IN", { timeZone: "Asia/Kolkata", weekday: "short", hour: "numeric", minute: "2-digit", hour12: true }).format(finish);
  return (
    <figure aria-label="Sending plan" className="space-y-3">
      <div className="flex h-9 w-full gap-px overflow-hidden rounded-md border bg-muted/40" role="img" aria-label={`Takes about ${duration(totalSecs)}`}>
        {shown.map((s, i) => (
          <div
            key={i}
            style={{ flexGrow: Math.max(s.secs / shownTotal, 0.04), flexBasis: 0 }}
            title={`${s.label} · ${duration(s.secs)}`}
            className={cn("flex min-w-6 items-center overflow-hidden px-2 text-xs", s.kind === "send" ? "bg-brand/90 text-brand-foreground" : "bg-[repeating-linear-gradient(135deg,transparent_0_5px,var(--border)_5px_6px)] text-muted-foreground")}
          >
            <span className="truncate">{s.label}</span>
          </div>
        ))}
        {hidden > 0 ? <div className="flex items-center px-2 text-xs text-muted-foreground">+{hidden} more</div> : null}
      </div>
      <figcaption className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 text-sm">
        <span><span className="tabular font-medium">{people.toLocaleString("en-IN")}</span> messages over about <span className="tabular font-medium">{duration(totalSecs)}</span></span>
        <span className="text-muted-foreground">Done around <span className="tabular">{finishText}</span> if it starts now</span>
      </figcaption>
    </figure>
  );
}
