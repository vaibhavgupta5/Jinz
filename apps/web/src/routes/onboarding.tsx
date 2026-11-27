import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, type Me } from "@/lib/api";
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
      await api("/orgs", { method: "POST", body: { name } });
      await navigate({ to: "/" });
    } catch (err) {
      setError((err as Error).message);
    }
    setBusy(false);
  }

  return (
    <div className="flex min-h-svh items-center justify-center p-4">
      <form className="w-full max-w-sm space-y-4 rounded-lg border bg-card p-6" onSubmit={submit}>
        <div>
          <h1 className="text-xl font-semibold tracking-tight">Name your workspace</h1>
          <p className="mt-1 text-sm text-muted-foreground">Usually your business or agency name.</p>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="name">Workspace name</Label>
          <Input id="name" required maxLength={80} value={name} onChange={(e) => setName(e.target.value)} placeholder="Acme Ads" />
        </div>
        {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
        <Button type="submit" variant="brand" className="w-full" disabled={busy || !name.trim()}>
          Continue
        </Button>
      </form>
    </div>
  );
}
