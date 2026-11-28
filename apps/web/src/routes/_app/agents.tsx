import { createFileRoute } from "@tanstack/react-router";
import { Bot } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/agents")({ component: AgentsPage });

function AgentsPage() {
  return (
    <ComingSoon
      title="AI agents"
      description="Phone agents that talk with your customers."
      icon={Bot}
      what="AI agents that hold a real conversation on a call are on the way. For now you can send one-way calls from Calls: we speak your message or play your recording, then hang up."
    />
  );
}
