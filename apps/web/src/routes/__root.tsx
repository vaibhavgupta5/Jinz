import { Outlet, createRootRoute } from "@tanstack/react-router";
import { ConfirmProvider } from "@/components/app/confirm";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";

export const Route = createRootRoute({
  component: () => (
    <TooltipProvider delayDuration={200}>
      <ConfirmProvider>
        <Outlet />
      </ConfirmProvider>
      <Toaster richColors closeButton />
    </TooltipProvider>
  ),
});
