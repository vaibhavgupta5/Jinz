import { createFileRoute } from "@tanstack/react-router";
import { Phone } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/calls")({ component: CallsPage });

function CallsPage() {
  return (
    <ComingSoon
      title="Calls"
      description="Phone calls to your contacts."
      icon={Phone}
      what="Calling is not available yet. For now, Jinz works with WhatsApp: campaigns, automations, flows and the inbox."
    />
  );
}
