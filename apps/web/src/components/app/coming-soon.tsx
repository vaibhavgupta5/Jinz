import type { LucideIcon } from "lucide-react";
import { EmptyState } from "@/components/app/empty-state";
import { PageHeader } from "@/components/app/page-header";

/** Placeholder for pages that are built in a later phase (see docs/SPEC.md §16). */
export function ComingSoon({
  title,
  description,
  icon,
  what,
}: {
  title: string;
  description: string;
  icon: LucideIcon;
  what: string;
}) {
  return (
    <>
      <PageHeader title={title} description={description} />
      <EmptyState icon={icon} title="Not built yet" description={what} />
    </>
  );
}
