import { createFileRoute } from "@tanstack/react-router";
import { Phone } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/calls")({
  component: () => (
    <ComingSoon
      title="Calls"
      description="Every call, with recording and summary."
      icon={Phone}
      what="Call log, browser dialer, recordings, transcripts and AI summaries."
    />
  ),
});
