import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { supabase } from "@/lib/supabase";

export const Route = createFileRoute("/login")({
  validateSearch: (s: Record<string, unknown>): { invite?: string } => (typeof s.invite === "string" ? { invite: s.invite } : {}),
  beforeLoad: async () => {
    const { data } = await supabase.auth.getSession();
    if (data.session) throw redirect({ to: "/" });
  },
  component: Login,
});

function friendly(message: string): string {
  const m = message.toLowerCase();
  if (m.includes("invalid login")) return "That email and password do not match.";
  if (m.includes("already registered")) return "This email already has an account. Try logging in.";
  if (m.includes("password")) return "Your password needs at least 8 characters.";
  if (m.includes("rate")) return "Too many tries. Please wait a minute and try again.";
  return "Something went wrong. Please try again.";
}

function Login() {
  const { invite } = Route.useSearch();
  // Keep the invite through sign-up and email confirmation; the app accepts it after login.
  if (invite) { try { localStorage.setItem("jinz-invite", invite); } catch { /* storage blocked: invite link must be reopened after login */ } }
  const navigate = useNavigate();
  const [mode, setMode] = useState<"login" | "signup">("login");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    if (mode === "login") {
      const { error } = await supabase.auth.signInWithPassword({ email, password });
      if (error) setError(friendly(error.message));
      else await navigate({ to: "/" });
    } else {
      const { data, error } = await supabase.auth.signUp({ email, password });
      if (error) setError(friendly(error.message));
      else if (data.session) await navigate({ to: "/" });
      else setNotice("Check your email and click the link to confirm your account, then log in.");
    }
    setBusy(false);
  }

  return (
    <div className="flex min-h-svh items-center justify-center p-4">
      <form className="w-full max-w-sm space-y-4 rounded-lg border bg-card p-6" onSubmit={submit}>
        <div>
          <h1 className="text-xl font-semibold tracking-tight">
            {mode === "login" ? "Log in to Jinz" : "Create your Jinz account"}
          </h1>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="email">Work email</Label>
          <Input id="email" type="email" autoComplete="email" required value={email}
            onChange={(e) => setEmail(e.target.value)} placeholder="you@company.com" />
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="password">Password</Label>
          <Input id="password" type="password" required minLength={8}
            autoComplete={mode === "login" ? "current-password" : "new-password"}
            value={password} onChange={(e) => setPassword(e.target.value)} />
        </div>
        {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
        {notice ? <p role="status" className="text-sm text-muted-foreground">{notice}</p> : null}
        <Button type="submit" variant="brand" className="w-full" disabled={busy}>
          {busy ? "Please wait…" : mode === "login" ? "Log in" : "Create account"}
        </Button>
        <button type="button" className="w-full text-center text-sm text-muted-foreground underline-offset-4 hover:underline"
          onClick={() => { setMode(mode === "login" ? "signup" : "login"); setError(null); setNotice(null); }}>
          {mode === "login" ? "New here? Create an account" : "Already have an account? Log in"}
        </button>
      </form>
    </div>
  );
}
