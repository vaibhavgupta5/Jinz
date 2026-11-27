import { cn } from "@/lib/utils";

export type Tone = "success" | "warning" | "danger" | "info" | "neutral";

const pill: Record<Tone, string> = {
  success: "bg-success/15 text-[oklch(0.4_0.12_152)] dark:text-[oklch(0.82_0.13_152)]",
  warning: "bg-warning/25 text-[oklch(0.4_0.09_78)] dark:text-[oklch(0.86_0.12_82)]",
  danger: "bg-destructive/12 text-[oklch(0.45_0.19_27)] dark:text-[oklch(0.78_0.14_25)]",
  info: "bg-info/15 text-[oklch(0.42_0.12_245)] dark:text-[oklch(0.8_0.1_245)]",
  neutral: "bg-muted text-muted-foreground",
};
const dot: Record<Tone, string> = {
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-destructive",
  info: "bg-info",
  neutral: "bg-muted-foreground/60",
};

/** One status look everywhere: a small tinted pill with a dot. */
export function StatusBadge({ tone, label, hint }: { tone: Tone; label: string; hint?: string }) {
  return (
    <span title={hint} className={cn("inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-xs font-medium", pill[tone])}>
      <span className={cn("size-1.5 rounded-full", dot[tone])} aria-hidden />
      {label}
    </span>
  );
}
