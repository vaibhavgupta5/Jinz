import { cn } from "@/lib/utils";

export type Tone = "success" | "warning" | "danger" | "info" | "neutral";

const dot: Record<Tone, string> = {
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-destructive",
  info: "bg-info",
  neutral: "bg-muted-foreground/60",
};

/** Dot + label, like the Delivery column in Ads Manager. */
export function StatusBadge({ tone, label, hint }: { tone: Tone; label: string; hint?: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 text-sm" title={hint}>
      <span className={cn("size-2 rounded-full", dot[tone])} aria-hidden />
      {label}
    </span>
  );
}
