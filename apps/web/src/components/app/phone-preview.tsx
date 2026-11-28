import { AvatarInitial } from "@/components/app/avatar-initial";

/** A chat as the person will see it. */
export function PhonePreview({ name, text, label }: { name: string; text: string; label?: string }) {
  return (
    <figure className="w-full max-w-xs overflow-hidden rounded-2xl border bg-card shadow-sm" aria-label={label ?? "How it looks on their phone"}>
      <div className="flex items-center gap-2.5 border-b bg-muted/60 px-3 py-2.5">
        <AvatarInitial name={name} className="size-7 text-[0.6875rem]" />
        <div className="min-w-0 leading-tight"><p className="truncate text-sm font-medium">{name}</p><p className="text-xs text-muted-foreground">online</p></div>
      </div>
      <div className="min-h-40 bg-[color-mix(in_oklch,var(--brand)_7%,var(--background))] p-3">
        <div className="w-fit max-w-[88%] rounded-lg rounded-tl-sm border bg-card px-3 py-2 text-sm shadow-xs">
          <p className="whitespace-pre-wrap break-words">{text || <span className="text-muted-foreground">Your message will show here as you type.</span>}</p>
          <p className="tabular mt-1 text-right text-[0.6875rem] text-muted-foreground">10:30 am</p>
        </div>
      </div>
    </figure>
  );
}
