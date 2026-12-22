import { expect, test } from "@playwright/test";
import type {
  CorrectionReason,
  DebitNote,
  DebitNoteInput,
  Invoice,
  InvoiceDebitNotesResponse,
} from "../src/api";

const company = {
  id: "company-dn",
  nit: "900123456",
  dv: "7",
  legal_name: "Empresa Notas Débito",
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

const debitCorrectionReasons: CorrectionReason[] = [
  { id: "dn-reason-1", document_id: 4, code: "1", description: "Intereses" },
  { id: "dn-reason-2", document_id: 4, code: "2", description: "Gastos por cobrar" },
  { id: "dn-reason-3", document_id: 4, code: "3", description: "Cambio del valor" },
  { id: "dn-reason-4", document_id: 4, code: "4", description: "Otros" },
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

test("shows debit notes section with debited total and existing debit notes", async ({
  page,
}) => {
  await injectSession(page);

  const existingDebitNote: DebitNote = {
    id: "dn-existing-1",
    invoice_id: authorizedInvoice.id,
    status: "authorized",
    correction_reason_id: "dn-reason-1",
    observations: "Intereses de mora",
    number: "ND10",
    cude: "cude-nd-123",
    payload: {
      ...authorizedInvoice.payload,
      items: [
        {
          description: "Intereses de mora",
          quantity: "1",
          unit_price: "50000",
          discount_percent: "0",
          tax_percent: "19",
        },
      ],
    },
    totals: {
      subtotal: "50000.00",
      discount: "0.00",
      tax: "9500.00",
      total: "59500.00",
    },
    created_at: "2026-12-21",
  };

  const debitNotesResponse: InvoiceDebitNotesResponse = {
    invoice_total: "238000.00",
    debited_total: "59500.00",
    items: [existingDebitNote],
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
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes`) {
      return route.fulfill({ json: debitNotesResponse });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("4");
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  await expect(page.getByRole("heading", { name: "Notas débito", exact: true })).toBeVisible();
  const stats = page.locator(".debit-notes-stats");
  await expect(stats).toContainText("Total debitado");
  await expect(stats).toContainText("59.500");
  await expect(stats).toContainText("Total factura");
  await expect(stats).toContainText("238.000");
  await expect(stats).not.toContainText("Saldo disponible");

  const list = page.locator(".debit-notes-list");
  await expect(list).toContainText("ND10");
  await expect(list).toContainText("CUDE: cude-nd-123");
  await expect(list).toContainText("1 - Intereses");
  await expect(list).toContainText("Aceptada en sandbox");
});

test("creates and issues a debit note exceeding the original invoice total", async ({ page }) => {
  await injectSession(page);

  let state: InvoiceDebitNotesResponse = {
    invoice_total: "238000.00",
    debited_total: "0.00",
    items: [],
  };
  let capturedCreateBody: DebitNoteInput | null = null;
  let capturedIssueKey = "";
  let createdNote: DebitNote | null = null;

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
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes` &&
      request.method() === "POST"
    ) {
      capturedCreateBody = request.postDataJSON() as DebitNoteInput;
      createdNote = {
        id: "dn-new-1",
        invoice_id: authorizedInvoice.id,
        status: "draft",
        correction_reason_id: capturedCreateBody.correction_reason_id,
        observations: capturedCreateBody.observations,
        payload: capturedCreateBody.payload,
        totals: {
          subtotal: "300000.00",
          discount: "0.00",
          tax: "57000.00",
          total: "357000.00",
        },
        created_at: "2026-12-22",
      };
      return route.fulfill({ status: 201, json: createdNote });
    }
    if (
      path === `/companies/${company.id}/debit-notes/dn-new-1/issue` &&
      request.method() === "POST"
    ) {
      capturedIssueKey = request.headers()["idempotency-key"] ?? "";
      const issued: DebitNote = {
        ...createdNote!,
        status: "authorized",
        number: "ND11",
        cude: "cude-debit-11",
      };
      state = {
        invoice_total: "238000.00",
        debited_total: "357000.00",
        items: [issued],
      };
      return route.fulfill({ status: 202, json: issued });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("4");
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota débito" }).click();

  const form = page.locator(".debit-note-form");
  await expect(form.getByLabel("Motivo de corrección")).toBeVisible();
  await form.getByLabel("Motivo de corrección").selectOption("dn-reason-3");
  await form.getByLabel("Observaciones (opcional)").fill("Ajuste de tarifa por alcance adicional");
  await form.getByRole("spinbutton", { name: "Cantidad" }).fill("3");
  await expect(form.locator(".grand-total dd")).toContainText("357.000");

  await form.getByRole("button", { name: "Crear y emitir nota débito" }).click();

  await expect(page.locator(".debit-note-form")).toHaveCount(0);
  await expect(page.locator(".debit-notes-list")).toContainText("ND11");
  await expect(page.locator(".debit-notes-list")).toContainText("CUDE: cude-debit-11");
  await expect(page.locator(".debit-notes-stats")).toContainText("357.000");

  expect(capturedCreateBody).not.toBeNull();
  expect(capturedCreateBody!.correction_reason_id).toBe("dn-reason-3");
  expect(capturedCreateBody!.observations).toBe("Ajuste de tarifa por alcance adicional");
  expect(capturedCreateBody!.payload.items[0].quantity).toBe("3");
  expect(capturedIssueKey).toMatch(/^[\da-f-]{36}$/);
});

test("blocks debit note submission when total is not positive", async ({ page }) => {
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
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({
        json: {
          invoice_total: "238000.00",
          debited_total: "0.00",
          items: [],
        },
      });
    }
    if (
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes` &&
      request.method() === "POST"
    ) {
      createCalls++;
      return route.fulfill({ status: 201, json: {} });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota débito" }).click();

  const form = page.locator(".debit-note-form");
  await form.getByRole("spinbutton", { name: "Precio unitario" }).fill("0");
  await expect(form.getByRole("alert")).toContainText("debe ser mayor a cero");
  await expect(form.getByRole("button", { name: "Crear y emitir nota débito" })).toBeDisabled();
  expect(createCalls).toBe(0);
});

test("reconciles an unknown debit note and locks editing while awaiting result", async ({
  page,
}) => {
  await injectSession(page);

  let reconcileCalls = 0;
  let note: DebitNote = {
    id: "dn-unknown-1",
    invoice_id: authorizedInvoice.id,
    status: "unknown",
    content_locked: true,
    correction_reason_id: "dn-reason-1",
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
  let state: InvoiceDebitNotesResponse = {
    invoice_total: "238000.00",
    debited_total: "0.00",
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
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes`) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/debit-notes/${note.id}/reconcile` &&
      request.method() === "POST"
    ) {
      reconcileCalls++;
      note = {
        ...note,
        status: "authorized",
        number: "ND12",
        cude: "cude-reconciled-nd-12",
        provider_message: null,
      };
      state = {
        invoice_total: "238000.00",
        debited_total: "119000.00",
        items: [note],
      };
      return route.fulfill({ json: note });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  const list = page.locator(".debit-notes-list");
  await expect(list).toContainText("Resultado por confirmar");
  await expect(list).toContainText("Tiempo de espera agotado");
  await expect(list.getByRole("button", { name: "Editar" })).toHaveCount(0);
  await expect(list.getByRole("button", { name: "Emitir nota débito" })).toHaveCount(0);

  await list.getByRole("button", { name: "Consultar resultado" }).click();

  await expect(list).toContainText("ND12");
  await expect(list).toContainText("CUDE: cude-reconciled-nd-12");
  await expect(list).toContainText("Aceptada en sandbox");
  await expect(list.getByRole("button", { name: "Consultar resultado" })).toHaveCount(0);
  expect(reconcileCalls).toBe(1);
});

test("hides debit notes section on non-authorized invoices", async ({ page }) => {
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

  await expect(page.locator(".debit-notes-section")).toHaveCount(0);
});

test("does not loop when debit note correction reasons catalog fails and recovers on manual retry", async ({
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
    if (path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes`) {
      return route.fulfill({
        json: {
          invoice_total: "238000.00",
          debited_total: "0.00",
          items: [],
        },
      });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      expect(url.searchParams.get("document_id")).toBe("4");
      catalogCalls++;
      if (catalogCalls === 1) {
        return route.fulfill({
          status: 500,
          json: { detail: "Catálogo de motivos temporalmente no disponible" },
        });
      }
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();
  await page.getByRole("button", { name: "Nueva nota débito" }).click();

  const form = page.locator(".debit-note-form");
  await expect(form).toContainText("Catálogo de motivos temporalmente no disponible");
  await page.waitForTimeout(300);
  expect(catalogCalls).toBe(1);

  await form.getByRole("button", { name: "Reintentar" }).click();

  await expect(form.getByLabel("Motivo de corrección")).toBeEnabled();
  await expect(form.getByLabel("Motivo de corrección")).toHaveValue("dn-reason-1");
  await expect(form).not.toContainText("Catálogo de motivos temporalmente no disponible");
  expect(catalogCalls).toBe(2);
});

test("edits a debit note with validation_error via PATCH and re-issues it", async ({ page }) => {
  await injectSession(page);

  let patchCalls = 0;
  let capturedPatchBody: DebitNoteInput | null = null;
  let issueCalls = 0;
  let capturedIssueKey = "";

  let note: DebitNote = {
    id: "dn-val-err-1",
    invoice_id: authorizedInvoice.id,
    status: "validation_error",
    content_locked: false,
    correction_reason_id: "dn-reason-1",
    observations: "Observación inicial ND",
    validation_errors: ["Precio unitario requerido"],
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
      notes: "Observación inicial ND",
    },
    totals: {
      subtotal: "200000.00",
      discount: "0.00",
      tax: "38000.00",
      total: "238000.00",
    },
    created_at: "2026-12-22",
  };

  let state: InvoiceDebitNotesResponse = {
    invoice_total: "238000.00",
    debited_total: "0.00",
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
      path === `/companies/${company.id}/invoices/${authorizedInvoice.id}/debit-notes` &&
      request.method() === "GET"
    ) {
      return route.fulfill({ json: state });
    }
    if (
      path === `/companies/${company.id}/debit-notes/${note.id}` &&
      request.method() === "PATCH"
    ) {
      patchCalls++;
      capturedPatchBody = request.postDataJSON() as DebitNoteInput;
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
        debited_total: "0.00",
        items: [note],
      };
      return route.fulfill({ status: 200, json: note });
    }
    if (
      path === `/companies/${company.id}/debit-notes/${note.id}/issue` &&
      request.method() === "POST"
    ) {
      issueCalls++;
      capturedIssueKey = request.headers()["idempotency-key"] ?? "";
      note = {
        ...note,
        status: "authorized",
        content_locked: true,
        number: "ND15",
        cude: "cude-edited-nd-15",
      };
      state = {
        invoice_total: "238000.00",
        debited_total: "119000.00",
        items: [note],
      };
      return route.fulfill({ status: 202, json: note });
    }
    if (path === `/companies/${company.id}/catalogs/correction-notes`) {
      return route.fulfill({ json: { document_id: 4, items: debitCorrectionReasons } });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await page.getByRole("button", { name: `Abrir factura ${authorizedInvoice.number}` }).click();

  const list = page.locator(".debit-notes-list");
  await expect(list).toContainText("Precio unitario requerido");
  await list.getByRole("button", { name: "Editar" }).click();

  const form = page.locator(".debit-note-form");
  await expect(form).toContainText("EDITAR NOTA DÉBITO");
  await expect(form.getByLabel("Motivo de corrección")).toHaveValue("dn-reason-1");
  await expect(form.getByLabel("Observaciones (opcional)")).toHaveValue("Observación inicial ND");
  await expect(form.getByRole("spinbutton", { name: "Cantidad" })).toHaveValue("2");

  await form.getByLabel("Motivo de corrección").selectOption("dn-reason-2");
  await form.getByLabel("Observaciones (opcional)").fill("Observación corregida ND");
  await form.getByRole("spinbutton", { name: "Cantidad" }).fill("1");
  await form.getByRole("button", { name: "Guardar cambios" }).click();

  await expect(page.locator(".debit-note-form")).toHaveCount(0);
  await expect(list).toContainText("Observación corregida ND");
  await expect(list).toContainText("119.000");
  expect(patchCalls).toBe(1);
  expect(capturedPatchBody).not.toBeNull();
  expect(capturedPatchBody!.correction_reason_id).toBe("dn-reason-2");
  expect(capturedPatchBody!.observations).toBe("Observación corregida ND");
  expect(capturedPatchBody!.payload.items[0].quantity).toBe("1");

  await list.getByRole("button", { name: "Emitir nota débito" }).click();

  await expect(list).toContainText("ND15");
  await expect(list).toContainText("CUDE: cude-edited-nd-15");
  await expect(list).toContainText("Aceptada en sandbox");
  await expect(list.getByRole("button", { name: "Editar" })).toHaveCount(0);
  expect(issueCalls).toBe(1);
  expect(capturedIssueKey).toMatch(/^[\da-f-]{36}$/);
});
