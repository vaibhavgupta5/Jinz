import { useEffect, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";

const items = [
  { label: "Home", to: "/" },
  { label: "Inbox", to: "/inbox" },
  { label: "Campaigns", to: "/campaigns" },
  { label: "Flows", to: "/flows" },
  { label: "Automations", to: "/automations" },
  { label: "Calls", to: "/calls" },
  { label: "AI agents", to: "/agents" },
  { label: "Contacts", to: "/contacts" },
  { label: "Library", to: "/library" },
  { label: "Reports", to: "/reports" },
  { label: "Settings", to: "/settings" },
  { label: "Billing and credits", to: "/settings/billing" },
] as const;

export function CommandPalette() {
  const [open, setOpen] = useState(false);
  const navigate = useNavigate();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        setOpen((o) => !o);
      }
    };
    const toggle = () => setOpen((o) => !o);
    window.addEventListener("keydown", onKey);
    window.addEventListener("jinz:palette", toggle);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("jinz:palette", toggle);
    };
  }, []);

  return (
    <CommandDialog open={open} onOpenChange={setOpen}>
      <CommandInput placeholder="Go to a page…" />
      <CommandList>
        <CommandEmpty>Nothing found.</CommandEmpty>
        <CommandGroup heading="Pages">
          {items.map((i) => (
            <CommandItem
              key={i.to}
              onSelect={() => {
                setOpen(false);
                void navigate({ to: i.to });
              }}
            >
              {i.label}
            </CommandItem>
          ))}
        </CommandGroup>
      </CommandList>
    </CommandDialog>
  );
}
