import { useEffect, useRef, useState } from "react";
import type { Session } from "@supabase/supabase-js";
import { configured, passwordSetupLink, supabase } from "../api";

export function useSession(onSignedOut: () => void) {
  const [session, setSession] = useState<Session | null>(null);
  const [needsPassword, setNeedsPassword] = useState(passwordSetupLink);
  const [ready, setReady] = useState(!configured);
  const latestOnSignedOut = useRef(onSignedOut);
  latestOnSignedOut.current = onSignedOut;

  useEffect(() => {
    if (!supabase) return;
    supabase.auth.getSession().then(({ data }) => {
      setSession(data.session);
      setReady(true);
    });
    const { data } = supabase.auth.onAuthStateChange((event, next) => {
      if (event === "PASSWORD_RECOVERY") setNeedsPassword(true);
      setSession(next);
      setReady(true);
      if (!next) latestOnSignedOut.current();
    });
    return () => data.subscription.unsubscribe();
  }, []);

  return {
    session,
    ready,
    needsPassword,
    passwordSaved: () => setNeedsPassword(false),
  };
}
