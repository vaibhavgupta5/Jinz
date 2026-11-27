import type { ReactNode } from "react";
import { Check } from "lucide-react";

const points = [
  "Send WhatsApp campaigns slowly, so your number stays safe.",
  "Answer every chat together in one shared inbox.",
  "Follow up automatically, even at night.",
  "Pay in rupees, only for what you use.",
];

const sample = [
  { who: "Asha Verma", text: "What is the price for the annual plan?", time: "3m", unread: true },
  { who: "Rohit Mehta", text: "Thanks, I will check and let you know", time: "47m" },
  { who: "Imran Qureshi", text: "Can you call me tomorrow morning?", time: "3h" },
];

export function AuthLayout({ children }: { children: ReactNode }) {
  return (
    <div className="grid min-h-svh lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
      <div className="flex flex-col px-6 py-8 sm:px-12">
        <div className="flex items-center gap-2.5">
          <span className="flex size-8 items-center justify-center rounded-lg bg-brand text-sm font-bold text-brand-foreground" aria-hidden>J</span>
          <span className="text-base font-semibold tracking-tight">Jinz</span>
        </div>
        <main className="mx-auto flex w-full max-w-sm flex-1 flex-col justify-center py-10">{children}</main>
        <p className="text-xs text-muted-foreground">Jinz is not made by or connected to WhatsApp or Meta.</p>
      </div>
      <aside aria-hidden className="relative hidden flex-col justify-center gap-10 overflow-hidden bg-sidebar px-14 text-sidebar-foreground lg:flex">
        <div className="max-w-md">
          <h2 className="text-balance text-3xl font-semibold leading-tight tracking-tight text-sidebar-accent-foreground">Reach every lead on WhatsApp, without the busywork.</h2>
          <ul className="mt-6 space-y-3">
            {points.map((p) => (
              <li key={p} className="flex gap-3 text-[0.9375rem]">
                <Check className="mt-0.5 size-4 shrink-0 text-sidebar-primary" />
                <span>{p}</span>
              </li>
            ))}
          </ul>
        </div>
        <figure className="max-w-md">
          <div className="overflow-hidden rounded-xl border border-sidebar-border bg-background text-foreground shadow-2xl shadow-black/30">
            <div className="flex items-center justify-between border-b px-4 py-2.5 text-sm font-medium">
              Inbox
              <span className="rounded-full bg-brand px-2 py-0.5 text-xs text-brand-foreground">1 new</span>
            </div>
            <ul className="divide-y">
              {sample.map((m) => (
                <li key={m.who} className="flex items-center gap-3 px-4 py-3">
                  <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-semibold">{m.who[0]}</span>
                  <span className="min-w-0 flex-1">
                    <span className={m.unread ? "block text-sm font-semibold" : "block text-sm font-medium"}>{m.who}</span>
                    <span className="block truncate text-sm text-muted-foreground">{m.text}</span>
                  </span>
                  <span className="tabular text-xs text-muted-foreground">{m.time}</span>
                </li>
              ))}
            </ul>
          </div>
          <figcaption className="mt-3 text-xs text-sidebar-muted">Sample conversations, for illustration.</figcaption>
        </figure>
      </aside>
    </div>
  );
}
