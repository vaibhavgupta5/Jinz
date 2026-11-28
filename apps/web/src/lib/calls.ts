import type { Tone } from "@/components/app/status-badge";

export const callTone: Record<string, { tone: Tone; label: string }> = {
  queued: { tone: "neutral", label: "Waiting" },
  ringing: { tone: "info", label: "Ringing" },
  in_progress: { tone: "info", label: "Speaking" },
  completed: { tone: "success", label: "Answered" },
  busy: { tone: "warning", label: "Busy" },
  no_answer: { tone: "warning", label: "No answer" },
  failed: { tone: "danger", label: "Failed" },
  canceled: { tone: "neutral", label: "Cancelled" },
};
export const campaignTone: Record<string, { tone: Tone; label: string }> = {
  running: { tone: "success", label: "Calling" },
  paused: { tone: "warning", label: "Paused" },
  completed: { tone: "neutral", label: "Finished" },
  stopped: { tone: "warning", label: "Stopped" },
};
