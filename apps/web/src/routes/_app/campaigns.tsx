import { createFileRoute } from "@tanstack/react-router";
import { Megaphone } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/campaigns")({
  component: () => (
    <ComingSoon
      title="Campaigns"
      description="Send WhatsApp messages or call lists to many people."
      icon={Megaphone}
      what="Create a campaign step by step, see the cost before you launch, and track replies."
    />
  ),
});
