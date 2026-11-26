import { createFileRoute } from "@tanstack/react-router";
import { Wallet } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/settings/billing")({
  component: () => (
    <ComingSoon
      title="Billing and credits"
      description="Add credits and see what you spent."
      icon={Wallet}
      what="Top up with UPI or card, see usage and download GST invoices."
    />
  ),
});
