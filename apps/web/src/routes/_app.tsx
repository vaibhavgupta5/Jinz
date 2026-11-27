import { Outlet, createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { LogOut, Search } from "lucide-react";
import { AppSidebar } from "@/components/app/app-sidebar";
import { CommandPalette } from "@/components/app/command-palette";
import { ThemeToggle } from "@/components/app/theme-toggle";
import { Button } from "@/components/ui/button";
import { SimBanner } from "@/components/app/sim-banner";
import { api, q, setCurrentOrg, type Me } from "@/lib/api";
import { supabase } from "@/lib/supabase";
import { Separator } from "@/components/ui/separator";
import { SidebarInset, SidebarProvider, SidebarTrigger } from "@/components/ui/sidebar";

export const Route = createFileRoute("/_app")({
  beforeLoad: async () => {
    const { data } = await supabase.auth.getSession();
    if (!data.session) throw redirect({ to: "/login" });
    let token: string | null = null;
    try { token = localStorage.getItem("jinz-invite"); } catch { /* ignore */ }
    if (token) {
      try { await api("/invites/accept", { method: "POST", body: { token } }); } catch { /* invalid or already used: continue without it */ }
      try { localStorage.removeItem("jinz-invite"); } catch { /* ignore */ }
    }
    const me = await api<Me>("/me");
    if (me.orgs.length === 0) throw redirect({ to: "/onboarding" });
    setCurrentOrg(me.orgs[0].id);
    return { me };
  },
  component: AppLayout,
});

function AppLayout() {
  const navigate = useNavigate();
  const credits = useQuery(q.credits());
  const config = useQuery(q.config());
  return (
    <SidebarProvider>
      <a href="#main" className="sr-only focus:not-sr-only focus:fixed focus:left-2 focus:top-2 focus:z-50 focus:rounded-md focus:bg-background focus:px-3 focus:py-2 focus:text-sm focus:shadow-md">Skip to content</a>
      <AppSidebar creditsPaise={credits.data?.available_paise ?? 0} />
      <SidebarInset>
        {config.data?.simulation ? <SimBanner /> : null}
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
            <Button variant="ghost" size="sm" onClick={async () => { await supabase.auth.signOut(); await navigate({ to: "/login" }); }}>
              <LogOut /> Log out
            </Button>
          </div>
        </header>
        <main id="main" tabIndex={-1} className="mx-auto outline-none w-full max-w-6xl flex-1 p-4 md:p-6">
          <Outlet />
        </main>
      </SidebarInset>
      <CommandPalette />
    </SidebarProvider>
  );
}
