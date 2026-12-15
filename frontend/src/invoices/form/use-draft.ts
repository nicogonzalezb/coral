import { useState } from "react";
import { blankDraft } from "../../api";
import type { Draft, Invoice, Item } from "../../api";

const blankItem = (): Item => ({
  description: "",
  quantity: "1",
  unit_price: "0",
  discount_percent: "0",
  tax_percent: "19",
});

export function useDraft(invoice: Invoice | null) {
  const [draft, setDraft] = useState<Draft>(() => invoice?.payload || blankDraft());
  const [dirty, setDirty] = useState(false);

  function change<K extends keyof Draft>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }));
    setDirty(true);
  }

  function changeCustomer(key: keyof Draft["customer"], value: string) {
    change("customer", { ...draft.customer, [key]: value });
  }

  function changeItem(index: number, key: keyof Item, value: string) {
    change(
      "items",
      draft.items.map((i, n) => (n === index ? { ...i, [key]: value } : i)),
    );
  }

  function changePaymentForm(value: Draft["payment_form"]) {
    change("payment_form", value);
    if (value === "cash") change("due_date", null);
  }

  return {
    draft,
    dirty,
    change,
    changeCustomer,
    changeItem,
    changePaymentForm,
    addItem: () => change("items", [...draft.items, blankItem()]),
    removeItem: (index: number) => change("items", draft.items.filter((_, n) => n !== index)),
    markSaved: () => setDirty(false),
  };
}

export type DraftEditor = ReturnType<typeof useDraft>;
