import type { ReactNode } from "react";

/** A title, a short explanation, then the controls below. Used for every settings block. */
export function SettingsSection({ id, title, description, children }: { id: string; title: string; description: string; children: ReactNode }) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="scroll-mt-20 border-t py-9 first:border-t-0 first:pt-0">
      <h2 id={`${id}-title`} className="text-base font-semibold">{title}</h2>
      <p className="mt-1.5 max-w-prose text-sm text-muted-foreground">{description}</p>
      <div className="mt-5 min-w-0 space-y-4">{children}</div>
    </section>
  );
}
