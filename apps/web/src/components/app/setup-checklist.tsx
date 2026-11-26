import { Link } from "@tanstack/react-router";
import { Check } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { cn } from "@/lib/utils";

export type SetupStep = { id: string; title: string; hint: string; to: string; done: boolean };

export function SetupChecklist({ steps }: { steps: SetupStep[] }) {
  const done = steps.filter((s) => s.done).length;
  const next = steps.find((s) => !s.done);
  return (
    <section className="rounded-lg border bg-card p-5" aria-labelledby="setup-title">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 id="setup-title" className="text-base font-semibold">
            Get set up
          </h2>
          <p className="text-sm text-muted-foreground">
            {done} of {steps.length} done. Most people finish in about 10 minutes.
          </p>
        </div>
        <div className="w-32">
          <Progress value={(done / steps.length) * 100} aria-label="Setup progress" />
        </div>
      </div>
      <ol className="mt-4 divide-y">
        {steps.map((s) => (
          <li key={s.id} className="flex items-center gap-3 py-3">
            <span
              className={cn(
                "flex size-6 shrink-0 items-center justify-center rounded-full border text-xs",
                s.done ? "border-brand bg-brand text-brand-foreground" : "text-muted-foreground",
              )}
              aria-hidden
            >
              {s.done ? <Check className="size-3.5" /> : null}
            </span>
            <div className="min-w-0 flex-1">
              <p className={cn("text-sm font-medium", s.done && "text-muted-foreground line-through")}>
                {s.title}
              </p>
              <p className="text-sm text-muted-foreground">{s.hint}</p>
            </div>
            {!s.done ? (
              <Button asChild size="sm" variant={next?.id === s.id ? "brand" : "outline"}>
                <Link to={s.to}>{next?.id === s.id ? "Start" : "Open"}</Link>
              </Button>
            ) : null}
          </li>
        ))}
      </ol>
    </section>
  );
}
