import { Link, useRouterState } from "@tanstack/react-router";
import {
  Bot,
  Contact,
  Home,
  Inbox,
  Library,
  Megaphone,
  Phone,
  Settings,
  BarChart3,
  Wallet,
  Zap,
} from "lucide-react";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";
import { formatPaise } from "@/lib/format";

const nav = [
  { to: "/", label: "Home", icon: Home },
  { to: "/inbox", label: "Inbox", icon: Inbox },
  { to: "/campaigns", label: "Campaigns", icon: Megaphone },
  { to: "/automations", label: "Automations", icon: Zap },
  { to: "/calls", label: "Calls", icon: Phone },
  { to: "/agents", label: "AI agents", icon: Bot },
  { to: "/contacts", label: "Contacts", icon: Contact },
  { to: "/library", label: "Library", icon: Library },
  { to: "/reports", label: "Reports", icon: BarChart3 },
] as const;

export function AppSidebar({ creditsPaise }: { creditsPaise: number }) {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const active = (to: string) => (to === "/" ? path === "/" : path.startsWith(to));

  return (
    <Sidebar collapsible="icon">
      <SidebarHeader>
        <div className="flex items-center gap-2 px-2 py-1.5">
          <span className="flex size-7 items-center justify-center rounded-md bg-primary text-sm font-bold text-brand">
            J
          </span>
          <span className="text-base font-semibold tracking-tight group-data-[collapsible=icon]:hidden">
            Jinz
          </span>
        </div>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupContent>
            <SidebarMenu>
              {nav.map(({ to, label, icon: Icon }) => (
                <SidebarMenuItem key={to}>
                  <SidebarMenuButton asChild isActive={active(to)} tooltip={label}>
                    <Link to={to}>
                      <Icon />
                      <span>{label}</span>
                    </Link>
                  </SidebarMenuButton>
                </SidebarMenuItem>
              ))}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton asChild tooltip="Credits" isActive={active("/settings/billing")}>
              <Link to="/settings/billing">
                <Wallet />
                <span className="tabular">{formatPaise(creditsPaise)} credits</span>
              </Link>
            </SidebarMenuButton>
          </SidebarMenuItem>
          <SidebarMenuItem>
            <SidebarMenuButton asChild tooltip="Settings" isActive={active("/settings") && !active("/settings/billing")}>
              <Link to="/settings">
                <Settings />
                <span>Settings</span>
              </Link>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}

