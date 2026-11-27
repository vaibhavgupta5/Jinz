import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { AuthLayout } from "@/components/app/auth-layout";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { supabase } from "@/lib/supabase";
import { cn } from "@/lib/utils";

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
  if (m.includes("invalid login")) return "That email and password do not match. Check them and try again.";
  if (m.includes("already registered")) return "This email already has an account. Log in instead.";
  if (m.includes("password")) return "Your password needs at least 8 characters.";
  if (m.includes("rate") || m.includes("security purposes")) return "Too many tries. Wait a minute and try again.";
  return "Something went wrong. Please try again.";
}

type Mode = "login" | "signup" | "forgot";

function Login() {
  const { invite } = Route.useSearch();
  // Keep the invite through sign-up and email confirmation; the app accepts it after login.
  if (invite) { try { localStorage.setItem("jinz-invite", invite); } catch { /* storage blocked: reopen the invite link after login */ } }
  const navigate = useNavigate();
  const [mode, setMode] = useState<Mode>(invite ? "signup" : "login");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [show, setShow] = useState(false);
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
    } else if (mode === "signup") {
      const { data, error } = await supabase.auth.signUp({ email, password });
      if (error) setError(friendly(error.message));
      else if (data.session) await navigate({ to: "/" });
      else setNotice("We sent you an email. Click the link in it to confirm your account, then log in.");
    } else {
      const { error } = await supabase.auth.resetPasswordForEmail(email, { redirectTo: `${window.location.origin}/reset` });
      if (error) setError(friendly(error.message));
      else setNotice("If that email has an account, a reset link is on its way. Check your inbox.");
    }
    setBusy(false);
  }

  const switchTo = (m: Mode) => { setMode(m); setError(null); setNotice(null); };

  return (
    <AuthLayout>
      {mode !== "forgot" ? (
        <div role="tablist" aria-label="Log in or create account" className="mb-8 grid grid-cols-2 rounded-lg bg-muted p-1 text-sm">
          {(["login", "signup"] as const).map((m) => (
            <button key={m} role="tab" type="button" aria-selected={mode === m} onClick={() => switchTo(m)}
              className={cn("rounded-md py-1.5 font-medium transition-colors", mode === m ? "bg-background shadow-sm" : "text-muted-foreground hover:text-foreground")}>
              {m === "login" ? "Log in" : "Create account"}
            </button>
          ))}
        </div>
      ) : null}
      <h1 className="text-2xl font-semibold tracking-tight">
        {mode === "login" ? "Welcome back" : mode === "signup" ? "Start sending in minutes" : "Reset your password"}
      </h1>
      <p className="mt-1.5 text-sm text-muted-foreground">
        {mode === "login" ? "Log in to your workspace." : mode === "signup" ? "Create your account in a minute." : "Enter your email and we will send you a link."}
      </p>
      <form className="mt-6 space-y-4" onSubmit={submit} noValidate={false}>
        <div className="space-y-1.5">
          <Label htmlFor="email">Work email</Label>
          <Input id="email" type="email" inputMode="email" autoComplete="email" spellCheck={false} required value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@company.com" className="h-10" />
        </div>
        {mode !== "forgot" ? (
          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <Label htmlFor="password">Password</Label>
              {mode === "login" ? <button type="button" onClick={() => switchTo("forgot")} className="text-xs text-muted-foreground underline-offset-4 hover:text-foreground hover:underline">Forgot password?</button> : null}
            </div>
            <div className="relative">
              <Input id="password" type={show ? "text" : "password"} required minLength={8} autoComplete={mode === "login" ? "current-password" : "new-password"} value={password} onChange={(e) => setPassword(e.target.value)} className="h-10 pr-10" />
              <button type="button" onClick={() => setShow(!show)} aria-label={show ? "Hide password" : "Show password"} aria-pressed={show}
                className="absolute inset-y-0 right-0 flex w-10 items-center justify-center text-muted-foreground transition-colors hover:text-foreground">
                {show ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
              </button>
            </div>
            {mode === "signup" ? <p className="text-xs text-muted-foreground">At least 8 characters.</p> : null}
          </div>
        ) : null}
        <div aria-live="polite">
          {error ? <p role="alert" className="rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive">{error}</p> : null}
          {notice ? <p role="status" className="rounded-md bg-success/12 px-3 py-2 text-sm">{notice}</p> : null}
        </div>
        <Button type="submit" variant="brand" size="lg" className="w-full" disabled={busy}>
          {busy ? "Please wait…" : mode === "login" ? "Log in" : mode === "signup" ? "Create account" : "Send reset link"}
        </Button>
        {mode === "forgot" ? <Button type="button" variant="ghost" className="w-full" onClick={() => switchTo("login")}>Back to log in</Button> : null}
      </form>
    </AuthLayout>
  );
}
