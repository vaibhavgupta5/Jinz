import { Handle, Position, type NodeProps } from "@xyflow/react";
import { cn } from "@/lib/utils";
import { isTrigger, meta, summary, type FlowNode } from "@/lib/flows";

/** One step on the canvas. Looks the same for every kind, so the flow reads at a glance. */
export function StepNode({ id, type, data, selected }: NodeProps<FlowNode>) {
  const m = meta[type];
  const Icon = m.icon;
  const problems = (data as { __problems?: string[] }).__problems ?? [];
  const live = (data as { __live?: number }).__live;
  const trig = isTrigger(type);
  return (
    <div
      aria-label={`${m.title}. ${summary(type, data)}`}
      className={cn(
        "w-[260px] rounded-xl border bg-card text-card-foreground shadow-sm transition-shadow",
        selected && "border-brand ring-2 ring-brand/40",
        problems.length > 0 && !selected && "border-destructive/60",
      )}
    >
      {!trig ? <Handle type="target" position={Position.Top} className="!size-2.5 !border-2 !border-background !bg-muted-foreground" /> : null}
      <div className="flex items-start gap-3 p-3.5">
        <span className={cn("flex size-9 shrink-0 items-center justify-center rounded-lg", trig ? "bg-brand text-brand-foreground" : type === "end" ? "bg-muted text-muted-foreground" : "bg-accent text-accent-foreground")}>
          <Icon className="size-[1.125rem]" aria-hidden />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-semibold">{m.title}</p>
          <p className="mt-0.5 line-clamp-2 break-words text-xs text-muted-foreground">{summary(type, data) || m.help}</p>
        </div>
      </div>
      {problems.length > 0 ? <p className="border-t bg-destructive/10 px-3.5 py-1.5 text-xs text-destructive">{problems[0]}</p> : null}
      {live ? <p className="tabular border-t px-3.5 py-1.5 text-xs text-muted-foreground">{live} {live === 1 ? "person is" : "people are"} here now</p> : null}
      {m.handles.length === 1 ? (
        <Handle id="out" type="source" position={Position.Bottom} className="!size-2.5 !border-2 !border-background !bg-brand" />
      ) : (
        m.handles.map((h, i) => (
          <Handle key={h.id} id={h.id} type="source" position={Position.Bottom} style={{ left: `${((i + 1) / (m.handles.length + 1)) * 100}%` }} className="!size-2.5 !border-2 !border-background !bg-brand">
            <span className="pointer-events-none absolute left-1/2 top-3 -translate-x-1/2 whitespace-nowrap rounded bg-muted px-1.5 py-0.5 text-[0.6875rem] font-medium text-muted-foreground">{h.label}</span>
          </Handle>
        ))
      )}
      {m.handles.length > 1 ? <div className="h-4" aria-hidden /> : null}
      <span className="sr-only">{id}</span>
    </div>
  );
}
