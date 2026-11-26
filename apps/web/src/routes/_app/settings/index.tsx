import { createFileRoute } from "@tanstack/react-router";
import { Settings } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/settings/")({
  component: () => (
    <ComingSoon
      title="Settings"
      description="Numbers, AI keys, team and billing."
      icon={Settings}
      what="WhatsApp numbers, phone numbers, AI keys, team, billing and compliance."
    />
  ),
});
