import { Outlet, createRootRoute } from "@tanstack/react-router";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";

export const Route = createRootRoute({
  component: () => (
    <TooltipProvider delayDuration={200}>
      <Outlet />
      <Toaster richColors closeButton />
    </TooltipProvider>
  ),
});
