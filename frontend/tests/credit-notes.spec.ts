import { expect, test } from "@playwright/test";
import type {
  CorrectionReason,
  CreditNote,
  CreditNoteInput,
  Invoice,
  InvoiceCreditNotesResponse,
} from "../src/api";

const company = {
  id: "company-cn",
  nit: "900123456",
  dv: "7",
  legal_name: "Empresa Notas Crédito",
  environment: "sandbox" as const,
  role: "admin",
  can_issue: true,
  issue_block_reason: null,
  can_view_provider_history: true,
};

const authorizedInvoice: Invoice = {
  id: "inv-auth-1",
  status: "authorized",
  number: "SETP100",
  created_at: "2026-12-20",
  payload: {
    issue_date: "2026-12-20",
    due_date: null,
    currency: "COP",
    payment_form: "cash",
    payment_method: "bank_transfer",
    customer: {
      document_type: "NIT",
      document_number: "900111222",
      name: "Cliente Factura Autorizada",
      email: "cliente@example.com",
      address: "Calle 10 # 20-30",
      city: "149",
      phone: "3001234567",
      dv: "1",
      type_organization: "company",
    },
    items: [
      {
        description: "Suscripción anual",
        quantity: "2",
        unit_price: "100000",
        discount_percent: "0",
        tax_percent: "19",
      },
    ],
    notes: "",
  },
  totals: {
    subtotal: "200000.00",
    discount: "0.00",
    tax: "38000.00",
    total: "238000.00",
  },
};

const correctionReasons: CorrectionReason[] = [
  { id: "reason-1", document_id: 5, code: "1", description: "Devolución parcial de los bienes y/o no aceptación parcial del servicio" },
  { id: "reason-2", document_id: 5, code: "2", description: "Anulación de factura electrónica" },
  { id: "reason-3", document_id: 5, code: "3", description: "Rebaja o descuento parcial o total" },
];

async function injectSession(page: import("@playwright/test").Page) {
  await page.addInitScript(() =>
    localStorage.setItem(
      "sb-coral-ui-test-auth-token",
      JSON.stringify({
        access_token: "test-token",
        refresh_token: "test-refresh",
        expires_at: Math.floor(Date.now() / 1000) + 3600,
        expires_in: 3600,
        token_type: "bearer",
        user: {
          id: "user-test",
          aud: "authenticated",
          email: "test@example.com",
          app_metadata: {},
          user_metadata: {},
          created_at: "2026-01-01T00:00:00Z",
        },
      }),
    ),
  );
  await page.route("https://coral-ui-test.supabase.co/**", (route) =>
    route.fulfill({ json: {} }),
  );
}

test("shows credit notes section with available balance and existing credit notes", async ({
  page,
}) => {
  await injectSession(page);

  const existingCreditNote: CreditNote = {
    id: "cn-existing-1",
    invoice_id: authorizedInvoice.id,
    status: "authorized",
    correction_reason_id: "reason-1",
    observations: "Devolución de una unidad",
    number: "NC10",
    cude: "cude-abc-123",
    payload: {
      ...authorizedInvoice.payload,
      items: [
        {
          description: "Suscripción anual",
          quantity: "1",
          unit_price: "100000",
          discount_percent: "0",
          tax_percent: "19",
        },
      ],
    },
    totals: {
      subtotal: "100000.00",
      discount: "0.00",
      tax: "19000.00",
      total: "119000.00",
    },
    created_at: "2026-12-21",
  };

  const creditNotesResponse: InvoiceCreditNotesResponse = {
    invoice_total: "238000.00",
    credited_total: "119000.00",
    available_balance: "119000.00",
    items: [existingCreditNote],
  };

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname;
    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes`) {
      return route.fulfill({ json: creditNotesResponse });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("5");
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  await expect(page.getByRole("heading", { name: "Notas crédito", exact: true })).toBeVisible();
  const stats = page.locator(".credit-notes-stats");
  await expect(stats).toContainText("Saldo disponible");
  await expect(stats).toContainText("119.000");
  await expect(stats).toContainText("Total acreditado");

  const list = page.locator(".credit-notes-list");
  await expect(list).toContainText("NC10");
  await expect(list).toContainText("CUDE: cude-abc-123");
  await expect(list).toContainText("1 - Devolución parcial");
  await expect(list).toContainText("Aceptada en sandbox");
});

test("creates and issues a partial credit note and refreshes balance", async ({ page }) => {
  await injectSession(page);

  let state: InvoiceCreditNotesResponse = {
    invoice_total: "238000.00",
    credited_total: "0.00",
    available_balance: "238000.00",
    items: [],
  };
  let capturedCreateBody: CreditNoteInput | null = null;
  let capturedIssueKey = "";
  let createdNote: CreditNote | null = null;

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname;

    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes` &&
      request.method() === "POST"
    ) {
      capturedCreateBody = request.postDataJSON() as CreditNoteInput;
      createdNote = {
        id: "cn-new-1",
        invoice_id: authorizedInvoice.id,
        status: "draft",
        correction_reason_id: capturedCreateBody.correction_reason_id,
        observations: capturedCreateBody.observations,
        payload: capturedCreateBody.payload,
        totals: {
          subtotal: "100000.00",
          discount: "0.00",
          tax: "19000.00",
          total: "119000.00",
        },
        created_at: "2026-12-22",
      };
      return route.fulfill({ status: 201, json: createdNote });
    }
    if (
      path === `/companies/${company.id}/credit-notes/cn-new-1/issue` &&
      request.method() === "POST"
    ) {
      capturedIssueKey = request.headers()["idempotency-key"] ?? "";
      const issued: CreditNote = {
        ...createdNote!,
        status: "authorized",
        number: "NC11",
        cude: "cude-partial-11",
      };
      state = {
        invoice_total: "238000.00",
        credited_total: "119000.00",
        available_balance: "119000.00",
        items: [issued],
      };
      return route.fulfill({ status: 202, json: issued });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("5");
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota crédito" }).click();

  const form = page.locator(".credit-note-form");
  await expect(form.getByLabel("Motivo de corrección")).toBeVisible();
  await form.getByLabel("Motivo de corrección").selectOption("reason-3");
  await form.getByLabel("Observaciones (opcional)").fill("Descuento acordado");
  await form.getByRole("spinbutton", { name: "Cantidad" }).fill("1");
  await expect(form.locator(".grand-total dd")).toContainText("119.000");

  await form.getByRole("button", { name: "Crear y emitir nota crédito" }).click();

  await expect(page.locator(".credit-note-form")).toHaveCount(0);
  await expect(page.locator(".credit-notes-list")).toContainText("NC11");
  await expect(page.locator(".credit-notes-list")).toContainText("CUDE: cude-partial-11");
  await expect(page.locator(".credit-notes-stats")).toContainText("119.000");

  expect(capturedCreateBody).not.toBeNull();
  expect(capturedCreateBody!.correction_reason_id).toBe("reason-3");
  expect(capturedCreateBody!.observations).toBe("Descuento acordado");
  expect(capturedCreateBody!.payload.items[0].quantity).toBe("1");
  expect(capturedIssueKey).toMatch(/^[\da-f-]{36}$/);
});

test("blocks credit note submission when total exceeds available balance", async ({ page }) => {
  await injectSession(page);

  let createCalls = 0;

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;

    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({
        json: {
          invoice_total: "238000.00",
          credited_total: "138000.00",
          available_balance: "100000.00",
          items: [],
        },
      });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes` &&
      request.method() === "POST"
    ) {
      createCalls++;
      return route.fulfill({ status: 201, json: {} });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota crédito" }).click();

  const form = page.locator(".credit-note-form");
  await expect(form.getByRole("alert")).toContainText("supera el saldo disponible");
  await expect(form.getByRole("button", { name: "Crear y emitir nota crédito" })).toBeDisabled();
  expect(createCalls).toBe(0);
});

test("reconciles an unknown credit note from the list", async ({ page }) => {
  await injectSession(page);

  let reconcileCalls = 0;
  let note: CreditNote = {
    id: "cn-unknown-1",
    invoice_id: authorizedInvoice.id,
    status: "unknown",
    correction_reason_id: "reason-1",
    payload: authorizedInvoice.payload,
    totals: {
      subtotal: "100000.00",
      discount: "0.00",
      tax: "19000.00",
      total: "119000.00",
    },
    provider_message: "Tiempo de espera agotado",
    created_at: "2026-12-22",
  };
  let state: InvoiceCreditNotesResponse = {
    invoice_total: "238000.00",
    credited_total: "0.00",
    available_balance: "238000.00",
    items: [note],
  };

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;

    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes`) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/credit-notes/${note.id}/reconcile` &&
      request.method() === "POST"
    ) {
      reconcileCalls++;
      note = {
        ...note,
        status: "authorized",
        number: "NC12",
        cude: "cude-reconciled-12",
        provider_message: null,
      };
      state = {
        invoice_total: "238000.00",
        credited_total: "119000.00",
        available_balance: "119000.00",
        items: [note],
      };
      return route.fulfill({ json: note });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  const list = page.locator(".credit-notes-list");
  await expect(list).toContainText("Resultado por confirmar");
  await expect(list).toContainText("Tiempo de espera agotado");

  await list.getByRole("button", { name: "Consultar resultado" }).click();

  await expect(list).toContainText("NC12");
  await expect(list).toContainText("CUDE: cude-reconciled-12");
  await expect(list).toContainText("Aceptada en sandbox");
  await expect(list.getByRole("button", { name: "Consultar resultado" })).toHaveCount(0);
  expect(reconcileCalls).toBe(1);
});

test("hides credit notes section on non-authorized invoices", async ({ page }) => {
  await injectSession(page);

  const draftInvoice: Invoice = {
    ...authorizedInvoice,
    id: "inv-draft-1",
    status: "draft",
    number: null,
  };

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [draftInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${draftInvoice.id}`) {
      return route.fulfill({ json: draftInvoice });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: /Abrir factura/i }).first().click();

  await expect(page.locator(".credit-notes-section")).toHaveCount(0);
});

test("does not loop when correction reasons catalog fails and recovers on manual retry", async ({
  page,
}) => {
  await injectSession(page);

  let catalogCalls = 0;

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname;

    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes`) {
      return route.fulfill({
        json: {
          invoice_total: "238000.00",
          credited_total: "0.00",
          available_balance: "238000.00",
          items: [],
        },
      });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("5");
      catalogCalls++;
      if (catalogCalls === 1) {
        return route.fulfill({
          status: 500,
          json: { detail: "Catálogo de motivos temporalmente no disponible" },
        });
      }
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota crédito" }).click();

  const form = page.locator(".credit-note-form");
  await expect(form).toContainText("Catálogo de motivos temporalmente no disponible");
  await page.waitForTimeout(300);
  expect(catalogCalls).toBe(1);

  await form.getByRole("button", { name: "Reintentar" }).click();

  await expect(form.getByLabel("Motivo de corrección")).toBeEnabled();
  await expect(form.getByLabel("Motivo de corrección")).toHaveValue("reason-1");
  await expect(form).not.toContainText("Catálogo de motivos temporalmente no disponible");
  expect(catalogCalls).toBe(2);
});

test("edits a credit note with validation_error via PATCH and re-issues it", async ({ page }) => {
  await injectSession(page);

  let patchCalls = 0;
  let capturedPatchBody: CreditNoteInput | null = null;
  let issueCalls = 0;
  let capturedIssueKey = "";

  let note: CreditNote = {
    id: "cn-val-err-1",
    invoice_id: authorizedInvoice.id,
    status: "validation_error",
    content_locked: false,
    correction_reason_id: "reason-1",
    observations: "Observación inicial",
    validation_errors: ["Cantidad excede el valor esperado"],
    payload: {
      ...authorizedInvoice.payload,
      items: [
        {
          description: "Suscripción anual",
          quantity: "2",
          unit_price: "100000",
          discount_percent: "0",
          tax_percent: "19",
        },
      ],
      notes: "Observación inicial",
    },
    totals: {
      subtotal: "200000.00",
      discount: "0.00",
      tax: "38000.00",
      total: "238000.00",
    },
    created_at: "2026-12-22",
  };

  let state: InvoiceCreditNotesResponse = {
    invoice_total: "238000.00",
    credited_total: "0.00",
    available_balance: "238000.00",
    items: [note],
  };

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname;

    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    if (path === `/companies/${company.id}/invoices`) {
      return route.fulfill({ json: { items: [authorizedInvoice] } });
    }
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}`) {
      return route.fulfill({ json: authorizedInvoice });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/credit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/credit-notes/${note.id}` &&
      request.method() === "PATCH"
    ) {
      patchCalls++;
      capturedPatchBody = request.postDataJSON() as CreditNoteInput;
      note = {
        ...note,
        status: "draft",
        correction_reason_id: capturedPatchBody.correction_reason_id,
        observations: capturedPatchBody.observations,
        validation_errors: [],
        payload: capturedPatchBody.payload,
        totals: {
          subtotal: "100000.00",
          discount: "0.00",
          tax: "19000.00",
          total: "119000.00",
        },
      };
      state = {
        invoice_total: "238000.00",
        credited_total: "0.00",
        available_balance: "238000.00",
        items: [note],
      };
      return route.fulfill({ status: 200, json: note });
    }
    if (
      path === `/companies/${company.id}/credit-notes/${note.id}/issue` &&
      request.method() === "POST"
    ) {
      issueCalls++;
      capturedIssueKey = request.headers()["idempotency-key"] ?? "";
      note = {
        ...note,
        status: "authorized",
        content_locked: true,
        number: "NC15",
        cude: "cude-edited-15",
      };
      state = {
        invoice_total: "238000.00",
        credited_total: "119000.00",
        available_balance: "119000.00",
        items: [note],
      };
      return route.fulfill({ status: 202, json: note });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 5, items: correctionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  const list = page.locator(".credit-notes-list");
  await expect(list).toContainText("Cantidad excede el valor esperado");
  await list.getByRole("button", { name: "Editar" }).click();

  const form = page.locator(".credit-note-form");
  await expect(form).toContainText("EDITAR NOTA CRÉDITO");
  await expect(form.getByLabel("Motivo de corrección")).toHaveValue("reason-1");
  await expect(form.getByLabel("Observaciones (opcional)")).toHaveValue("Observación inicial");
  await expect(form.getByRole("spinbutton", { name: "Cantidad" })).toHaveValue("2");

  await form.getByLabel("Motivo de corrección").selectOption("reason-3");
  await form.getByLabel("Observaciones (opcional)").fill("Observación corregida");
  await form.getByRole("spinbutton", { name: "Cantidad" }).fill("1");
  await form.getByRole("button", { name: "Guardar cambios" }).click();

  await expect(page.locator(".credit-note-form")).toHaveCount(0);
  await expect(list).toContainText("Observación corregida");
  await expect(list).toContainText("119.000");
  expect(patchCalls).toBe(1);
  expect(capturedPatchBody).not.toBeNull();
  expect(capturedPatchBody!.correction_reason_id).toBe("reason-3");
  expect(capturedPatchBody!.observations).toBe("Observación corregida");
  expect(capturedPatchBody!.payload.items[0].quantity).toBe("1");

  await list.getByRole("button", { name: "Emitir nota crédito" }).click();

  await expect(list).toContainText("NC15");
  await expect(list).toContainText("CUDE: cude-edited-15");
  await expect(list).toContainText("Aceptada en sandbox");
  await expect(list.getByRole("button", { name: "Editar" })).toHaveCount(0);
  expect(issueCalls).toBe(1);
  expect(capturedIssueKey).toMatch(/^[\da-f-]{36}$/);
});
