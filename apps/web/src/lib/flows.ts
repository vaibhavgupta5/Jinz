import dagre from "@dagrejs/dagre";
import type { Edge, Node } from "@xyflow/react";
import { Clock, CornerDownRight, Flag, GitBranch, Hourglass, KeyRound, MessageSquareReply, Percent, Send, Tag, UserPlus, CalendarClock, type LucideIcon } from "lucide-react";

export type Kind = "trigger_keyword" | "trigger_new" | "trigger_tag" | "trigger_time" | "send" | "tag" | "wait" | "wait_reply" | "condition" | "split" | "end";
export type StepData = Record<string, unknown>;
export type FlowNode = Node<StepData, Kind>;
export type Problem = { node_id: string | null; message: string };

export type Meta = { title: string; group: "Start" | "Do" | "Wait" | "Decide" | "Finish"; icon: LucideIcon; help: string; handles: { id: string; label: string }[]; data: StepData };

const one = [{ id: "out", label: "" }];
export const meta: Record<Kind, Meta> = {
  trigger_keyword: { title: "Someone writes a word", group: "Start", icon: KeyRound, help: "Starts when a message contains one of your words.", handles: one, data: { words: ["price"], match: "exact" } },
  trigger_new: { title: "A new person messages", group: "Start", icon: UserPlus, help: "Starts the first time someone new writes to you.", handles: one, data: {} },
  trigger_tag: { title: "A tag is added", group: "Start", icon: Tag, help: "Starts when a contact gets a tag.", handles: one, data: { tag: "" } },
  trigger_time: { title: "At a date and time", group: "Start", icon: CalendarClock, help: "Starts once, at the time you choose, for everyone with a tag (or everyone).", handles: one, data: { at: "", tag: "" } },
  send: { title: "Send a message", group: "Do", icon: Send, help: "Sends a WhatsApp message to the person.", handles: one, data: { body: "" } },
  tag: { title: "Add or remove a tag", group: "Do", icon: Tag, help: "Labels the person, so you can find them or start other flows.", handles: one, data: { tag: "", remove: false } },
  wait: { title: "Wait", group: "Wait", icon: Clock, help: "Pause for a while, then carry on.", handles: one, data: { minutes: 60 } },
  wait_reply: { title: "Wait for a reply", group: "Wait", icon: MessageSquareReply, help: "Pause until they reply, or until time runs out.", handles: [{ id: "replied", label: "Replied" }, { id: "timeout", label: "No reply" }], data: { minutes: 1440 } },
  condition: { title: "Check something", group: "Decide", icon: GitBranch, help: "Send people down a different path depending on a fact.", handles: [{ id: "yes", label: "Yes" }, { id: "no", label: "No" }], data: { kind: "replied" } },
  split: { title: "Split into two groups", group: "Decide", icon: Percent, help: "Sends some people one way and the rest another. Good for tests.", handles: [{ id: "a", label: "Group A" }, { id: "b", label: "Group B" }], data: { percent: 50 } },
  end: { title: "End", group: "Finish", icon: Flag, help: "The flow finishes here for this person.", handles: [], data: {} },
};
export const isTrigger = (k: string) => k.startsWith("trigger_");
export const groups: Meta["group"][] = ["Start", "Do", "Wait", "Decide", "Finish"];
export const ArrowIcon = CornerDownRight;
export const WaitIcon = Hourglass;

export function span(m: number): string {
  if (m % 1440 === 0) return `${m / 1440} ${m === 1440 ? "day" : "days"}`;
  if (m % 60 === 0) return `${m / 60} ${m === 60 ? "hour" : "hours"}`;
  return `${m} min`;
}

/** One line under the step's title so the canvas reads like a sentence. */
export function summary(k: Kind, d: StepData): string {
  switch (k) {
    case "trigger_keyword": return ((d.words as string[]) ?? []).filter(Boolean).map((w) => `“${w}”`).join(" or ") || "Add words to listen for";
    case "trigger_tag": return d.tag ? `Tag “${d.tag}”` : "Choose a tag";
    case "trigger_time": return d.at ? new Intl.DateTimeFormat("en-IN", { dateStyle: "medium", timeStyle: "short" }).format(new Date(d.at as string)) + (d.tag ? ` · tag “${d.tag}”` : " · everyone") : "Pick a date and time";
    case "trigger_new": return "First message from anyone new";
    case "send": return ((d.body as string) || (d.template_id ? "A saved message" : "")).replace(/\s+/g, " ").trim() || "Write the message";
    case "tag": return d.tag ? `${d.remove ? "Remove" : "Add"} “${d.tag}”` : "Type a tag";
    case "wait": return span(Number(d.minutes) || 0);
    case "wait_reply": return `Up to ${span(Number(d.minutes) || 0)}`;
    case "condition": return d.kind === "replied" ? "Have they replied?" : d.kind === "has_tag" ? `Has the tag “${d.tag ?? ""}”?` : d.kind === "field" ? `${d.field ?? "Detail"} is “${d.equals ?? ""}”?` : "Choose what to check";
    case "split": return `${d.percent ?? 50}% group A, the rest group B`;
    default: return "";
  }
}

export function newId(kind: Kind): string {
  return `${kind.replace("trigger_", "start_")}-${Math.random().toString(36).slice(2, 7)}`;
}

/** Tidy the layout top to bottom. */
export function layout(nodes: FlowNode[], edges: Edge[]): FlowNode[] {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: "TB", ranksep: 90, nodesep: 70 });
  g.setDefaultEdgeLabel(() => ({}));
  for (const n of nodes) g.setNode(n.id, { width: 260, height: 96 });
  for (const e of edges) g.setEdge(e.source, e.target);
  dagre.layout(g);
  return nodes.map((n) => {
    const p = g.node(n.id);
    return p ? { ...n, position: { x: p.x - 130, y: p.y - 48 } } : n;
  });
}

export function toGraph(nodes: FlowNode[], edges: Edge[]) {
  return {
    nodes: nodes.map((n) => ({ id: n.id, type: n.type, position: n.position, data: n.data })),
    edges: edges.map((e) => ({ id: e.id, source: e.source, target: e.target, sourceHandle: e.sourceHandle ?? "out" })),
  };
}

export function fromGraph(g: { nodes?: { id: string; type: Kind; position?: { x: number; y: number }; data?: StepData }[]; edges?: { id: string; source: string; target: string; sourceHandle?: string }[] }): { nodes: FlowNode[]; edges: Edge[] } {
  const nodes = (g.nodes ?? []).map((n, i) => ({ id: n.id, type: n.type, position: n.position ?? { x: 0, y: i * 140 }, data: n.data ?? {} }) as FlowNode);
  const edges = (g.edges ?? []).map((e) => ({ id: e.id, source: e.source, target: e.target, sourceHandle: e.sourceHandle ?? "out", type: "smoothstep" }) as Edge);
  return { nodes, edges };
}
