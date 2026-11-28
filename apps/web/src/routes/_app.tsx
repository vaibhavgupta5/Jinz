import { Outlet, createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { ChevronRight, Contact, Megaphone, Plus, Search, Zap } from "lucide-react";
import { Link, useRouterState } from "@tanstack/react-router";
import { AppSidebar } from "@/components/app/app-sidebar";
import { CommandPalette } from "@/components/app/command-palette";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { api, q, setCurrentOrg, type Me } from "@/lib/api";
import { supabase } from "@/lib/supabase";
import { cn } from "@/lib/utils";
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

const sections: [string, string][] = [
  ["/inbox", "Inbox"], ["/contacts", "Contacts"], ["/campaigns", "Campaigns"], ["/flows", "Flows"], ["/automations", "Automations"], ["/library", "Library"],
  ["/calls", "Calls"], ["/agents", "AI agents"], ["/reports", "Reports"], ["/settings/billing", "Credits"], ["/settings", "Settings"],
];

function AppLayout() {
  const navigate = useNavigate();
  const { me } = Route.useRouteContext();
  const path = useRouterState({ select: (s) => s.location.pathname });
  const credits = useQuery(q.credits());
  const section = path === "/" ? "Home" : (sections.find(([p]) => path.startsWith(p))?.[1] ?? "");
  const sub = path.endsWith("/new") ? "New" : null;
  const logout = async () => { await supabase.auth.signOut(); await navigate({ to: "/login" }); };

  return (
    <SidebarProvider>
      <a href="#main" className="sr-only focus:not-sr-only focus:fixed focus:left-2 focus:top-2 focus:z-50 focus:rounded-md focus:bg-background focus:px-3 focus:py-2 focus:text-sm focus:shadow-md">Skip to content</a>
      <AppSidebar orgName={me.orgs[0].name} email={me.user.email ?? "Account"} creditsPaise={credits.data?.available_paise ?? 0} onLogout={logout} />
      <SidebarInset className="bg-background">
        <header className="sticky top-0 z-20 flex h-14 shrink-0 items-center gap-3 border-b bg-background/95 px-4 backdrop-blur supports-[backdrop-filter]:bg-background/80">
          <SidebarTrigger aria-label="Toggle sidebar" />
          <nav aria-label="Breadcrumb" className="flex min-w-0 items-center gap-1 text-sm">
            <span className="truncate font-medium">{section}</span>
            {sub ? <><ChevronRight className="size-3.5 text-muted-foreground" aria-hidden /><span className="text-muted-foreground">{sub}</span></> : null}
          </nav>
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event("jinz:palette"))}
            className="mx-auto hidden h-9 w-full max-w-sm items-center gap-2 rounded-md border bg-muted/40 px-3 text-sm text-muted-foreground transition-colors hover:bg-muted md:flex"
          >
            <Search className="size-4" aria-hidden />
            <span className="flex-1 text-left">Search or jump to…</span>
            <kbd className="rounded border bg-background px-1.5 font-mono text-xs">Ctrl K</kbd>
          </button>
          <div className="ml-auto flex items-center gap-2 md:ml-0">
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="brand" size="sm"><Plus /> New</Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-52">
                <DropdownMenuItem asChild><Link to="/campaigns/new"><Megaphone /> Campaign</Link></DropdownMenuItem>
                <DropdownMenuItem asChild><Link to="/automations/new"><Zap /> Automation</Link></DropdownMenuItem>
                <DropdownMenuItem asChild><Link to="/contacts"><Contact /> Upload contacts</Link></DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </header>
        <main id="main" tabIndex={-1} className={cn("mx-auto w-full flex-1 px-4 py-6 outline-none md:px-8 md:py-8", path.startsWith("/inbox") || /^\/flows\/[^/]+/.test(path) ? "max-w-none" : "max-w-[1200px]")}>
          <Outlet />
        </main>
      </SidebarInset>
      <CommandPalette />
    </SidebarProvider>
  );
}
