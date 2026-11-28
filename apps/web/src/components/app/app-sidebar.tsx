import { Link, useRouterState } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { BarChart3, Bot, ChevronsUpDown, Contact, Home, Inbox, Library, LogOut, Megaphone, Moon, Phone, Settings, Sun, Wallet, Workflow, Zap } from "lucide-react";
import { useTheme } from "next-themes";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";
import { api, orgPath, type Conversation } from "@/lib/api";
import { formatPaise } from "@/lib/format";

type Item = { to: string; label: string; icon: typeof Home; soon?: boolean };
const groups: { label: string | null; items: Item[] }[] = [
  { label: null, items: [{ to: "/", label: "Home", icon: Home }] },
  { label: "Conversations", items: [{ to: "/inbox", label: "Inbox", icon: Inbox }, { to: "/contacts", label: "Contacts", icon: Contact }] },
  { label: "Reach out", items: [
    { to: "/campaigns", label: "Campaigns", icon: Megaphone },
    { to: "/flows", label: "Flows", icon: Workflow },
    { to: "/automations", label: "Automations", icon: Zap },
    { to: "/library", label: "Library", icon: Library },
  ] },
  { label: "Phone", items: [{ to: "/calls", label: "Calls", icon: Phone, soon: true }, { to: "/agents", label: "AI agents", icon: Bot, soon: true }] },
  { label: "Results", items: [{ to: "/reports", label: "Reports", icon: BarChart3 }] },
];

export function AppSidebar({ orgName, email, creditsPaise, onLogout }: { orgName: string; email: string; creditsPaise: number; onLogout: () => void }) {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const { resolvedTheme, setTheme } = useTheme();
  const active = (to: string) => (to === "/" ? path === "/" : path.startsWith(to));
  const unread = useQuery({
    queryKey: ["conversations", "open"],
    queryFn: () => api<{ conversations: Conversation[] }>(orgPath("/conversations?status=open")),
    refetchInterval: 5000,
  });
  const unreadCount = (unread.data?.conversations ?? []).reduce((n, c) => n + c.unread_count, 0);
  const low = creditsPaise < 5000;

  return (
    <Sidebar collapsible="icon">
      <SidebarHeader className="px-3 pt-3 group-data-[collapsible=icon]:px-2">
        <div className="flex items-center gap-2.5 px-1 py-1 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-brand text-sm font-bold text-brand-foreground" aria-hidden>J</span>
          <div className="min-w-0 group-data-[collapsible=icon]:hidden">
            <p className="truncate text-sm font-semibold leading-tight text-sidebar-accent-foreground">{orgName}</p>
            <p className="text-xs leading-tight text-sidebar-muted">Jinz workspace</p>
          </div>
        </div>
      </SidebarHeader>
      <SidebarContent className="px-1 pt-1 group-data-[collapsible=icon]:px-0">
        {groups.map((g, i) => (
          <SidebarGroup key={g.label ?? i} className="py-1 group-data-[collapsible=icon]:py-2 group-data-[collapsible=icon]:[&:not(:first-child)]:border-t group-data-[collapsible=icon]:[&:not(:first-child)]:border-sidebar-border">
            {g.label ? <SidebarGroupLabel className="h-7 text-[0.6875rem] font-medium uppercase tracking-wider text-sidebar-muted">{g.label}</SidebarGroupLabel> : null}
            <SidebarGroupContent>
              <SidebarMenu>
                {g.items.map(({ to, label, icon: Icon, soon }) => (
                  <SidebarMenuItem key={to}>
                    <SidebarMenuButton asChild isActive={active(to)} tooltip={label} className="h-9 data-[active=true]:bg-sidebar-accent data-[active=true]:font-medium data-[active=true]:[&>svg]:text-sidebar-primary">
                      <Link to={to}>
                        <Icon />
                        <span>{label}</span>
                      </Link>
                    </SidebarMenuButton>
                    {to === "/inbox" && unreadCount > 0 ? (
                      <span aria-hidden className="pointer-events-none absolute right-1.5 top-1.5 hidden size-2 rounded-full bg-sidebar-primary ring-2 ring-sidebar group-data-[collapsible=icon]:block" />
                    ) : null}
                    {to === "/inbox" && unreadCount > 0 ? (
                      <SidebarMenuBadge className="bg-sidebar-primary text-sidebar-primary-foreground tabular" aria-label={`${unreadCount} unread`}>{unreadCount}</SidebarMenuBadge>
                    ) : null}
                    {soon ? <SidebarMenuBadge className="text-[0.6875rem] font-normal text-sidebar-muted">Soon</SidebarMenuBadge> : null}
                  </SidebarMenuItem>
                ))}
              </SidebarMenu>
            </SidebarGroupContent>
          </SidebarGroup>
        ))}
      </SidebarContent>
      <SidebarFooter className="gap-2 p-3 group-data-[collapsible=icon]:p-2">
        <Link
          to="/settings/billing"
          className="group-data-[collapsible=icon]:hidden rounded-lg border border-sidebar-border bg-sidebar-accent/50 px-3 py-2.5 transition-colors hover:bg-sidebar-accent"
        >
          <span className="flex items-center gap-1.5 text-xs text-sidebar-muted"><Wallet className="size-3.5" aria-hidden /> Credits</span>
          <span className="tabular mt-0.5 block text-lg font-semibold leading-tight text-sidebar-accent-foreground">{formatPaise(creditsPaise)}</span>
          <span className={low ? "text-xs text-warning" : "text-xs text-sidebar-muted"}>{low ? "Running low. Add credits" : "Available to spend"}</span>
        </Link>
        <SidebarMenu className="hidden group-data-[collapsible=icon]:flex">
          <SidebarMenuItem>
            <SidebarMenuButton asChild tooltip={`${formatPaise(creditsPaise)} credits`} isActive={active("/settings/billing")}>
              <Link to="/settings/billing"><Wallet /><span>Credits</span></Link>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
        <SidebarMenu>
          <SidebarMenuItem>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <SidebarMenuButton size="lg" className="h-11 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:p-0!" tooltip="Account">
                  <span className="flex size-7 shrink-0 items-center justify-center rounded-full bg-sidebar-accent text-xs font-semibold uppercase text-sidebar-accent-foreground" aria-hidden>{email.slice(0, 1)}</span>
                  <span className="min-w-0 flex-1 truncate text-left text-sm group-data-[collapsible=icon]:hidden">{email}</span>
                  <ChevronsUpDown className="size-4 text-sidebar-muted group-data-[collapsible=icon]:hidden" aria-hidden />
                </SidebarMenuButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent side="top" align="start" className="w-60">
                <DropdownMenuLabel className="font-normal"><span className="block truncate text-sm font-medium">{orgName}</span><span className="block truncate text-xs text-muted-foreground">{email}</span></DropdownMenuLabel>
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild><Link to="/settings"><Settings /> Settings</Link></DropdownMenuItem>
                <DropdownMenuItem asChild><Link to="/settings/billing"><Wallet /> Credits</Link></DropdownMenuItem>
                <DropdownMenuItem onClick={() => setTheme(resolvedTheme === "dark" ? "light" : "dark")}>{resolvedTheme === "dark" ? <Sun /> : <Moon />} {resolvedTheme === "dark" ? "Light mode" : "Dark mode"}</DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem onClick={onLogout}><LogOut /> Log out</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}
