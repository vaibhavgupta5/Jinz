import { createFileRoute } from "@tanstack/react-router";
import { Library } from "lucide-react";
import { ComingSoon } from "@/components/app/coming-soon";

export const Route = createFileRoute("/_app/library")({
  component: () => (
    <ComingSoon
      title="Library"
      description="Voices, audio clips and saved messages."
      icon={Library}
      what="Pick a voice, upload your own recordings, and save message templates."
    />
  ),
});
