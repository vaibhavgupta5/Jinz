import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { toast } from "sonner";
import { AuthLayout } from "@/components/app/auth-layout";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, type Me } from "@/lib/api";
import { formatPaise } from "@/lib/format";
import { supabase } from "@/lib/supabase";

export const Route = createFileRoute("/onboarding")({
  beforeLoad: async () => {
    const { data } = await supabase.auth.getSession();
    if (!data.session) throw redirect({ to: "/login" });
    const me = await api<Me>("/me");
    if (me.orgs.length > 0) throw redirect({ to: "/" });
  },
  component: Onboarding,
});

function Onboarding() {
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const r = await api<{ welcome_paise?: number }>("/orgs", { method: "POST", body: { name } });
      if (r.welcome_paise) toast.success(`${formatPaise(r.welcome_paise)} of free credits added to try Jinz`);
      await navigate({ to: "/" });
    } catch (err) {
      setError((err as Error).message);
    }
    setBusy(false);
  }

  return (
    <AuthLayout>
      <h1 className="text-2xl font-semibold tracking-tight">Name your workspace</h1>
      <p className="mt-2 text-sm text-muted-foreground">Usually your business or agency name. You can invite your team next. New workspaces start with free credits to try WhatsApp campaigns.</p>
      <form className="mt-8 space-y-6" onSubmit={submit}>
        <div className="space-y-2">
          <Label htmlFor="name">Workspace name</Label>
          <Input id="name" required maxLength={80} autoComplete="organization" value={name} onChange={(e) => setName(e.target.value)} placeholder="Acme Ads" />
        </div>
        {error ? <p role="alert" className="rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive">{error}</p> : null}
        <Button type="submit" variant="brand" size="lg" className="w-full" disabled={busy || !name.trim()}>{busy ? "Creating…" : "Create workspace"}</Button>
      </form>
    </AuthLayout>
  );
}
