import { Outlet, createFileRoute } from "@tanstack/react-router";
import { Search } from "lucide-react";
import { AppSidebar } from "@/components/app/app-sidebar";
import { CommandPalette } from "@/components/app/command-palette";
import { ThemeToggle } from "@/components/app/theme-toggle";
import { Separator } from "@/components/ui/separator";
import { SidebarInset, SidebarProvider, SidebarTrigger } from "@/components/ui/sidebar";

export const Route = createFileRoute("/_app")({ component: AppLayout });

function AppLayout() {
  return (
    <SidebarProvider>
      {/* Credits are a placeholder until billing is built. */}
      <AppSidebar creditsPaise={0} />
      <SidebarInset>
        <header className="flex h-14 shrink-0 items-center gap-2 border-b px-4">
          <SidebarTrigger aria-label="Toggle sidebar" />
          <Separator orientation="vertical" className="mx-1 h-5" />
          <div className="ml-auto flex items-center gap-2 text-sm text-muted-foreground">
            <span className="hidden items-center gap-1.5 rounded-md border px-2 py-1 sm:inline-flex">
              <Search className="size-3.5" aria-hidden />
              Press <kbd className="rounded border bg-muted px-1 font-mono text-xs">Ctrl K</kbd> to jump
              anywhere
            </span>
            <ThemeToggle />
          </div>
        </header>
        <main className="mx-auto w-full max-w-6xl flex-1 p-4 md:p-6">
          <Outlet />
        </main>
      </SidebarInset>
      <CommandPalette />
    </SidebarProvider>
  );
}
