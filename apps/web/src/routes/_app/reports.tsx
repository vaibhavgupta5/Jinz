import { createFileRoute } from "@tanstack/react-router";
import { BarChart3 } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/reports")({
  component: () => (
    <ComingSoon
      title="Reports"
      description="See what is working."
      icon={BarChart3}
      what="Charts and tables for messages, calls and cost."
    />
  ),
});
