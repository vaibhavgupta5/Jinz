import { createFileRoute } from "@tanstack/react-router";
import { Bot } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/agents")({
  component: () => (
    <ComingSoon
      title="AI agents"
      description="Let AI answer or make calls using your own AI key."
      icon={Bot}
      what="Create an AI agent from a template, pick a voice, and test it before it talks to customers."
    />
  ),
});
