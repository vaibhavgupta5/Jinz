// Mirrors crates/wa/src/plan.rs so the screen can explain a pace before anything is saved.
// The server is the one that enforces the limits.

export type Pacing = {
  preset: "safe" | "batches" | "spread" | "quick" | "custom";
  per_message_secs: [number, number];
  batch_size: number | null;
  batch_gap_min: number;
  rest_every: number | null;
  rest_secs: [number, number];
  spread_hours: number | null;
};

export const FLOOR_SECS = 3;

const base: Pacing = { preset: "safe", per_message_secs: [20, 60], batch_size: null, batch_gap_min: 0, rest_every: 20, rest_secs: [120, 300], spread_hours: null };

export const presets: Record<Pacing["preset"], Pacing> = {
  safe: base,
  batches: { ...base, preset: "batches", per_message_secs: [10, 30], batch_size: 100, batch_gap_min: 30, rest_every: null },
  spread: { ...base, preset: "spread", spread_hours: 8, rest_every: null },
  quick: { ...base, preset: "quick", per_message_secs: [5, 15], rest_every: 50, rest_secs: [60, 120] },
  custom: { ...base, preset: "custom" },
};

export type Risk = "safe" | "faster" | "risky";

export function riskOf(p: Pacing): Risk {
  const lo = Math.max(p.per_message_secs[0], FLOOR_SECS);
  if (lo < 8 && p.batch_size === null && (p.rest_every === null || p.rest_every > 50)) return "risky";
  if (lo < 20 && p.batch_size === null && p.spread_hours === null) return "faster";
  return "safe";
}

export type Segment = { kind: "send" | "wait"; secs: number; label: string };

/** The plan as blocks of sending and waiting, for the timeline and the finish estimate. */
export function plan(p: Pacing, n: number): { segments: Segment[]; totalSecs: number } {
  if (n <= 0) return { segments: [], totalSecs: 0 };
  const avg = (a: [number, number]) => (a[0] + a[1]) / 2;
  const gap = p.spread_hours ? Math.max((p.spread_hours * 3600) / n, p.per_message_secs[0]) : avg(p.per_message_secs);
  const segments: Segment[] = [];
  let left = n;
  let batchNo = 1;
  const size = p.batch_size ?? n;
  while (left > 0) {
    const inBatch = Math.min(size, left);
    const rests = p.rest_every ? Math.floor((inBatch - 1) / p.rest_every) : 0;
    const secs = inBatch * gap + rests * avg(p.rest_secs);
    segments.push({ kind: "send", secs, label: p.batch_size ? `Batch ${batchNo}: ${inBatch}` : `${inBatch} messages` });
    left -= inBatch;
    if (left > 0 && p.batch_size) segments.push({ kind: "wait", secs: p.batch_gap_min * 60, label: `Wait ${duration(p.batch_gap_min * 60)}` });
    batchNo += 1;
  }
  return { segments, totalSecs: segments.reduce((t, s) => t + s.secs, 0) };
}

export function duration(secs: number): string {
  const m = Math.round(secs / 60);
  if (m < 1) return "under a minute";
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  const r = m % 60;
  if (h < 24) return r ? `${h} h ${r} min` : `${h} h`;
  const d = Math.floor(h / 24);
  return `${d} ${d === 1 ? "day" : "days"}${h % 24 ? ` ${h % 24} h` : ""}`;
}

export const presetInfo: Record<Pacing["preset"], { title: string; line: string; tag?: string }> = {
  safe: { title: "Safe", line: "One message every 20 to 60 seconds, with a short rest every 20.", tag: "Recommended" },
  batches: { title: "In batches", line: "100 messages, then wait 30 minutes, and repeat. Good for big lists." },
  spread: { title: "Spread over hours", line: "Spread the whole list evenly over a number of hours. Looks the most natural." },
  quick: { title: "Quick", line: "One message every 5 to 15 seconds. Faster, but WhatsApp is more likely to flag it." },
  custom: { title: "Custom", line: "Choose your own pace." },
};
