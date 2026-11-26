import { createFileRoute } from "@tanstack/react-router";
import { Inbox } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/inbox")({
  component: () => (
    <ComingSoon
      title="Inbox"
      description="Chat with your contacts on WhatsApp as a team."
      icon={Inbox}
      what="Your shared WhatsApp inbox: reply, assign chats and add notes."
    />
  ),
});
