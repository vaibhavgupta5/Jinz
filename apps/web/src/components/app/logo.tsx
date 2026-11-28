import { cn } from "@/lib/utils";

/** The Jinz mark: a J whose hook ends in a light dot — a message on its way. */
export function LogoMark({ className, tile = true }: { className?: string; tile?: boolean }) {
  return (
    <svg viewBox="0 0 64 64" className={cn("size-8 shrink-0", className)} aria-hidden>
      {tile ? <rect width="64" height="64" rx="16" className="fill-[#0f1a14]" /> : null}
      <path d="M42 12V34a11 11 0 0 1-22 0v-4" fill="none" strokeWidth="7" strokeLinecap="round" className={tile ? "stroke-[#4cd27f]" : "stroke-current"} />
      <circle cx="20" cy="20" r="3.6" className={tile ? "fill-[#e8f7ee]" : "fill-current"} />
    </svg>
  );
}

export function Logo({ className }: { className?: string }) {
  return (
    <span className={cn("flex items-center gap-2.5", className)}>
      <LogoMark />
      <span className="text-base font-semibold tracking-tight">Jinz</span>
    </span>
  );
}
