import { FlaskConical } from "lucide-react";

/** Shown whenever the server runs in simulation mode, so nobody mistakes fake sends for real ones. */
export function SimBanner() {
  return (
    <div role="status" className="flex items-center gap-2 border-b bg-warning/20 px-4 py-1.5 text-sm text-foreground">
      <FlaskConical className="size-4 shrink-0" aria-hidden />
      <span>
        <strong className="font-medium">Practice mode.</strong> Messages are not really sent to WhatsApp. Everything else works like the real thing.
      </span>
    </div>
  );
}
