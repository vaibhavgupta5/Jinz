import { cn } from "@/lib/utils";

const tints = [
  "bg-[oklch(0.93_0.04_152)] text-[oklch(0.35_0.08_152)] dark:bg-[oklch(0.3_0.05_152)] dark:text-[oklch(0.9_0.05_152)]",
  "bg-[oklch(0.94_0.01_152)] text-[oklch(0.35_0.015_152)] dark:bg-[oklch(0.3_0.012_152)] dark:text-[oklch(0.9_0.01_152)]",
  "bg-[oklch(0.92_0.03_175)] text-[oklch(0.35_0.06_175)] dark:bg-[oklch(0.3_0.04_175)] dark:text-[oklch(0.9_0.05_175)]",
];

/** Initial in a quietly tinted circle. The tint is stable per name, so a person looks the same everywhere. */
export function AvatarInitial({ name, className }: { name: string; className?: string }) {
  const clean = name.replace(/^\+/, "").trim();
  let h = 0;
  for (const ch of clean) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return (
    <span aria-hidden className={cn("flex size-8 shrink-0 items-center justify-center rounded-full text-xs font-semibold uppercase", tints[h % tints.length], className)}>
      {clean.slice(0, 1) || "?"}
    </span>
  );
}
