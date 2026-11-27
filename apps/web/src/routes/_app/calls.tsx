import { createFileRoute } from "@tanstack/react-router";
import { Phone } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/calls")({
  component: () => (
    <ComingSoon
      title="Calls"
      description="Every call, with recording and summary."
      icon={Phone}
      what="Phone calls need a phone line from a carrier (Plivo), which is not connected yet. Once it is, you will call from your browser and see recordings and summaries here."
    />
  ),
});
