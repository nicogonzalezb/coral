import { useEffect, useRef, useState } from "react";
import {
  authClient,
  clearResetParamsFromUrl,
  readResetError,
  readResetToken,
  setAccessTokenUserId,
} from "../api";

interface SessionState {
  data: {
    user: {
      id: string;
      email: string;
    };
  } | null;
  isPending: boolean;
}

const activeAuthClient = authClient;
const useAuthSessionState: () => SessionState = activeAuthClient
  ? () => activeAuthClient.useSession()
  : () => ({ data: null, isPending: false });

export function useSession(onSignedOut: () => void) {
  const { data, isPending } = useAuthSessionState();
  const [resetToken, setResetToken] = useState(readResetToken);
  const [resetError, setResetError] = useState(readResetError);
  const [passwordNotice, setPasswordNotice] = useState("");
  const [initialized, setInitialized] = useState(!authClient);
  const latestOnSignedOut = useRef(onSignedOut);
  latestOnSignedOut.current = onSignedOut;
  const previousUserId = useRef<string | null>(null);
  const currentUserId = data?.user.id ?? null;

  setAccessTokenUserId(currentUserId);

  useEffect(() => {
    if (!isPending) setInitialized(true);
  }, [isPending]);

  useEffect(() => {
    if (previousUserId.current && previousUserId.current !== currentUserId) {
      latestOnSignedOut.current();
    }
    previousUserId.current = currentUserId;
  }, [currentUserId]);

  function cancelReset() {
    clearResetParamsFromUrl();
    setResetToken("");
    setResetError("");
  }

  function passwordSaved() {
    clearResetParamsFromUrl();
    setResetToken("");
    setResetError("");
    setPasswordNotice(
      "Tu contraseña se actualizó. Inicia sesión con tu nueva contraseña.",
    );
  }

  return {
    session: data,
    ready: initialized,
    resetToken,
    resetError,
    passwordNotice,
    passwordSaved,
    cancelReset,
  };
}
