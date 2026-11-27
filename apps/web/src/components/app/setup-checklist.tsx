import { Link } from "@tanstack/react-router";
import { ArrowRight, Check } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export type SetupStep = { id: string; title: string; hint: string; to: string; done: boolean };

export function SetupChecklist({ steps }: { steps: SetupStep[] }) {
  const done = steps.filter((s) => s.done).length;
  const next = steps.find((s) => !s.done);
  return (
    <section className="overflow-hidden rounded-lg border bg-card" aria-labelledby="setup-title">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-4">
        <div>
          <h2 id="setup-title" className="text-base font-semibold">Get set up</h2>
          <p className="text-sm text-muted-foreground">{done} of {steps.length} done. Most people finish in about 10 minutes.</p>
        </div>
        <div className="flex items-center gap-3" role="progressbar" aria-valuemin={0} aria-valuemax={steps.length} aria-valuenow={done} aria-label="Setup progress">
          <div className="flex gap-1">
            {steps.map((s) => <span key={s.id} className={cn("h-1.5 w-8 rounded-full", s.done ? "bg-brand" : "bg-muted")} />)}
          </div>
        </div>
      </div>
      <ol className="divide-y">
        {steps.map((s, i) => (
          <li key={s.id} className={cn("flex items-center gap-4 px-5 py-3.5", next?.id === s.id && "bg-accent/40")}>
            <span className={cn("flex size-6 shrink-0 items-center justify-center rounded-full border text-xs font-medium", s.done ? "border-brand bg-brand text-brand-foreground" : "text-muted-foreground")} aria-hidden>
              {s.done ? <Check className="size-3.5" /> : i + 1}
            </span>
            <div className="min-w-0 flex-1">
              <p className={cn("text-sm font-medium", s.done && "text-muted-foreground")}>{s.title}{s.done ? <span className="sr-only"> (done)</span> : null}</p>
              {!s.done ? <p className="text-sm text-muted-foreground">{s.hint}</p> : null}
            </div>
            {!s.done ? (
              <Button asChild size="sm" variant={next?.id === s.id ? "brand" : "outline"}>
                <Link to={s.to}>{next?.id === s.id ? "Start" : "Open"}{next?.id === s.id ? <ArrowRight /> : null}</Link>
              </Button>
            ) : null}
          </li>
        ))}
      </ol>
    </section>
  );
}
