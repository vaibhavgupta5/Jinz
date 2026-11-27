import { createFileRoute } from "@tanstack/react-router";
import { Bot } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/agents")({
  component: () => (
    <ComingSoon
      title="AI agents"
      description="Let AI answer or make calls using your own AI key."
      icon={Bot}
      what="AI phone agents need a phone line and your AI key. Add the AI key in Settings now so you are ready when calling turns on."
    />
  ),
});
