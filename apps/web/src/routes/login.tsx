import { createFileRoute } from "@tanstack/react-router";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

export const Route = createFileRoute("/login")({ component: Login });

function Login() {
  const [email, setEmail] = useState("");
  return (
    <div className="flex min-h-svh items-center justify-center p-4">
      <form
        className="w-full max-w-sm space-y-4 rounded-lg border bg-card p-6"
        onSubmit={(e) => {
          e.preventDefault();
          // Real sign-in is wired up in the auth phase.
          toast.info("Sign-in is not connected yet.");
        }}
      >
        <div>
          <h1 className="text-xl font-semibold tracking-tight">Log in to Jinz</h1>
          <p className="mt-1 text-sm text-muted-foreground">We will email you a code.</p>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="email">Work email</Label>
          <Input
            id="email"
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder="you@company.com"
          />
        </div>
        <Button type="submit" variant="brand" className="w-full">
          Send code
        </Button>
      </form>
    </div>
  );
}
