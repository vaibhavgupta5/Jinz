import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";

type Options = { title?: string; confirmLabel?: string; danger?: boolean };
type Ask = (message: string, options?: Options) => Promise<boolean>;

const Ctx = createContext<Ask>(async () => false);

/** One calm confirmation dialog for the whole app, replacing the browser's own confirm box. */
export function ConfirmProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<{ message: string; options: Options } | null>(null);
  const resolver = useRef<(ok: boolean) => void>(() => {});
  const ask = useCallback<Ask>((message, options = {}) => new Promise((resolve) => {
    resolver.current = resolve;
    setState({ message, options });
  }), []);
  const close = (ok: boolean) => { resolver.current(ok); setState(null); };
  const o = state?.options;
  return (
    <Ctx.Provider value={ask}>
      {children}
      <AlertDialog open={!!state} onOpenChange={(open) => { if (!open) close(false); }}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{o?.title ?? "Are you sure?"}</AlertDialogTitle>
            <AlertDialogDescription>{state?.message}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel onClick={() => close(false)}>Cancel</AlertDialogCancel>
            <AlertDialogAction onClick={() => close(true)} className={cn(o?.danger !== false && buttonVariants({ variant: "destructive" }))}>{o?.confirmLabel ?? "Yes, do it"}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Ctx.Provider>
  );
}

export const useConfirm = () => useContext(Ctx);
