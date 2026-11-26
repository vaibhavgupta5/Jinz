import { createFileRoute } from "@tanstack/react-router";
import { Zap } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/automations")({
  component: () => (
    <ComingSoon
      title="Automations"
      description="Reply and follow up automatically."
      icon={Zap}
      what="Build simple if-this-then-that flows, like sending a WhatsApp message after a missed call."
    />
  ),
});
