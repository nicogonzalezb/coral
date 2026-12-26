import { useState } from "react";
import { configured } from "../api";
import { Login } from "../auth/login";
import { SetPassword } from "../auth/set-password";
import { useSession } from "../auth/use-session";
import { useInvoiceList } from "../invoices/use-invoice-list";
import { useInvoicePolling } from "../invoices/use-invoice-polling";
import { AppShell } from "../layout/app-shell";
import { useAccount } from "./use-account";
import { useNavigation } from "./use-navigation";

export function App() {
  const [error, setError] = useState("");
  const auth = useSession(() => clearSignedOutState());
  const account = useAccount(auth.session?.user.id, setError);
  const list = useInvoiceList(account.companyId, setError);
  const navigation = useNavigation(account.companyId, list.reload);
  useInvoicePolling(account.companyId, navigation.selected, navigation.setSelected);

  function clearSignedOutState() {
    account.clear();
    list.clear();
    navigation.reset();
  }

  if ((auth.resetToken || auth.resetError) && configured) {
    return (
      <SetPassword
        token={auth.resetToken}
        initialError={auth.resetError}
        onDone={auth.passwordSaved}
        onBack={auth.cancelReset}
      />
    );
  }
  if (!auth.ready)
    return (
      <main className="loading" role="status">
        Cargando Coral…
      </main>
    );
  if (!auth.session) return <Login notice={auth.passwordNotice} />;
  return (
    <AppShell
      sessionEmail={auth.session.user.email}
      account={account}
      list={list}
      navigation={navigation}
      error={error}
    />
  );
}
