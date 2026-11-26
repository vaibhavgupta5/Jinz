import { createFileRoute } from "@tanstack/react-router";
import { Contact } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/contacts")({
  component: () => (
    <ComingSoon
      title="Contacts"
      description="The people you talk to."
      icon={Contact}
      what="Upload contacts, make audiences, and see everything about a person in one place."
    />
  ),
});
