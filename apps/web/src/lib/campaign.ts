import type { Tone } from "@/components/app/status-badge";
import type { CampaignRow } from "@/lib/api";

/** What to show for a campaign. "Sending" only when messages are really going out. */
export function campaignStatus(c: Pick<CampaignRow, "status" | "pending" | "account_status">): { tone: Tone; label: string; hint?: string } {
  switch (c.status) {
    case "running":
      if (c.account_status && c.account_status !== "connected") return { tone: "warning", label: "Waiting for WhatsApp", hint: "The number is not connected, so nothing is being sent. Reconnect it in Settings." };
      if (c.pending === 0) return { tone: "info", label: "Finishing" };
      return { tone: "success", label: "Sending" };
    case "scheduled": return { tone: "info", label: "Scheduled" };
    case "completed": return { tone: "neutral", label: "Finished" };
    case "paused": return { tone: "warning", label: "Paused" };
    case "stopped": return { tone: "warning", label: "Stopped" };
    case "failed": return { tone: "danger", label: "Failed" };
    default: return { tone: "info", label: "Draft" };
  }
}
