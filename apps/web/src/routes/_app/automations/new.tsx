import { createFileRoute } from "@tanstack/react-router";
import { AutomationForm } from "@/components/app/automation-form";

export const Route = createFileRoute("/_app/automations/new")({ component: () => <AutomationForm /> });
