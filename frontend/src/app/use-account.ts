import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Me } from "../api";
import { getSetup } from "../admin-api";

const noCompanyCreation = { can_create_company: false };

function chooseCompanyId(me: Me, wanted: string) {
  return (
    me.companies.find((c) => c.id === wanted)?.id ||
    me.companies.find((c) => c.environment === "sandbox")?.id ||
    me.companies[0]?.id ||
    ""
  );
}

const fetchCompanyCreation = () => getSetup().catch(() => noCompanyCreation);

export function useAccount(userId: string | undefined, setError: (message: string) => void) {
  const [me, setMe] = useState<Me | null>(null);
  const [companyId, setCompanyId] = useState("");
  const [canCreateCompany, setCanCreateCompany] = useState(false);
  const latestRequest = useRef(0);

  const refreshMe = useCallback(async (preferred?: string) => {
    const request = ++latestRequest.current;
    try {
      const value = await api<Me>("/me");
      const setup = value.companies.length ? noCompanyCreation : await fetchCompanyCreation();
      if (request !== latestRequest.current) return;
      setCanCreateCompany(setup.can_create_company);
      setMe(value);
      setCompanyId((current) => chooseCompanyId(value, preferred ?? current));
    } catch (e) {
      if (request === latestRequest.current) setError((e as Error).message);
    }
  }, []);

  useEffect(() => {
    if (!userId) return;
    void refreshMe();
    return () => {
      latestRequest.current++;
    };
  }, [userId]);

  const clear = useCallback(() => {
    latestRequest.current++;
    setMe(null);
    setCompanyId("");
  }, []);

  const company = me?.companies.find((c) => c.id === companyId);

  return { me, company, companyId, setCompanyId, canCreateCompany, refreshMe, clear };
}

export type Account = ReturnType<typeof useAccount>;
