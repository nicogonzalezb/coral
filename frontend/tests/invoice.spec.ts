import { expect, test } from "@playwright/test";
import type { Draft, Invoice } from "../src/api";
import { formatCop } from "../src/money";

test("keeps tenant data separate and emits decimal-string draft only after review", async ({
  page,
}) => {
  const companies = ["a", "b"].map((id) => ({
    id,
    nit: "900123456",
    dv: "7",
    legal_name: `Empresa ${id.toUpperCase()}`,
    environment: "sandbox",
    role: "admin",
    can_issue: true,
    can_view_provider_history: true,
  }));
  let saved: Invoice | undefined;
  let issueCount = 0;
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
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    expect(request.headers().authorization).toBe("Bearer test-token");
    if (path === "/me")
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies },
      });
    const totals = {
      subtotal: "200.10",
      discount: "0.00",
      tax: "38.02",
      total: "238.12",
    };
    if (path.endsWith("/calculate")) return route.fulfill({ json: totals });
    if (path === "/companies/a/invoices" && request.method() === "POST") {
      const payload = request.postDataJSON() as Draft;
      expect(payload.items[0].quantity).toBe("2");
      expect(payload.items[0].unit_price).toBe("100.05");
      saved = {
        id: "inv-a",
        status: "draft",
        created_at: "2026-10-27",
        payload,
        totals,
      };
      return route.fulfill({ status: 201, json: saved });
    }
    if (path.endsWith("/issue")) {
      issueCount++;
      expect(request.headers()["idempotency-key"]).toMatch(/^[\da-f-]{36}$/);
      saved = {
        ...saved!,
        status: "unknown",
        provider_message: "Respuesta no confirmada",
      };
      return route.fulfill({ status: 202, json: saved });
    }
    if (path.endsWith("/reconcile")) {
      saved = { ...saved!, status: "authorized", number: "SETP123" };
      return route.fulfill({ json: saved });
    }
    if (path.endsWith("/inv-a")) return route.fulfill({ json: saved });
    return route.fulfill({
      json: { items: path.includes("/a/") && saved ? [saved] : [] },
    });
  });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Facturas de venta." }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Nueva factura" }).click();
  await page
    .getByRole("textbox", { name: "Nombre o razón social" })
    .fill("Cliente de prueba");
  await page
    .getByRole("textbox", { name: "Número de documento" })
    .fill("900111222");
  await page
    .getByRole("textbox", { name: "Correo del cliente" })
    .fill("cliente@example.com");
  await page
    .getByRole("textbox", { name: "Dirección", exact: true })
    .fill("Calle 10 # 20-30");
  await page.getByRole("textbox", { name: "Municipio" }).fill("149");
  await page.getByRole("textbox", { name: "Teléfono" }).fill("3001234567");
  await page
    .getByRole("textbox", { name: "Descripción", exact: true })
    .fill("Servicio de prueba");
  await page.getByRole("spinbutton", { name: "Cantidad" }).fill("2");
  await page
    .getByRole("spinbutton", { name: "Precio unitario" })
    .fill("100.05");
  await expect(page.locator(".grand-total dd")).toContainText("238,12");
  await page.screenshot({
    path: "test-results/invoice-form-desktop.png",
    fullPage: true,
  });
  await page.setViewportSize({ width: 375, height: 812 });
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({
    path: "test-results/invoice-form-mobile.png",
    fullPage: true,
  });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page
    .getByRole("button", { name: "Guardar y revisar", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Revisa tu factura." }),
  ).toBeVisible();
  expect(issueCount).toBe(0);
  await page
    .getByRole("button", { name: "Emitir factura de prueba", exact: true })
    .click();
  await page.getByRole("button", { name: "Confirmar emisión sandbox" }).evaluate((button) => {
    button.click();
    button.click();
  });
  await expect(
    page.getByText("Resultado por confirmar", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Emitir factura de prueba" }),
  ).toHaveCount(0);
  await page
    .getByRole("button", { name: "Consultar resultado del proveedor" })
    .click();
  await expect(page.getByRole("heading", { name: "SETP123." })).toBeVisible();
  expect(issueCount).toBe(1);
  await expect(
    page.getByRole("button", { name: "Solicitar PDF" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Solicitar XML" }),
  ).toBeVisible();
  await page
    .getByRole("combobox", { name: "Empresa activa" })
    .selectOption("b");
  await expect(
    page.getByRole("heading", { name: "Tu próxima venta empieza aquí" }),
  ).toBeVisible();
  await expect(
    page.getByText("Cliente de prueba", { exact: true }),
  ).toHaveCount(0);
});

test("login remains usable on mobile without horizontal page overflow", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Entra a Coral" }),
  ).toBeVisible();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({
    path: "test-results/login-mobile.png",
    fullPage: true,
  });
});

test("production tenant shows its own records and fails closed when issue configuration is absent", async ({ page }) => {
  const companies = [
    { id: "sandbox-company", nit: "900123456", dv: "7", legal_name: "Empresa Sandbox", environment: "sandbox", role: "admin", can_issue: true, can_view_provider_history: false },
    { id: "production-company", nit: "900654321", dv: "2", legal_name: "Empresa Producción", environment: "production", role: "admin", can_issue: false, issue_block_reason: "Configura la conexión y resolución de producción en el servidor.", can_view_provider_history: true },
  ];
  const totals = { subtotal: "10000.00", discount: "0.00", tax: "1900.00", total: "11900.00" };
  const draft: Invoice = {
    id: "production-draft",
    status: "draft",
    created_at: "2026-10-27",
    payload: {
      issue_date: "2026-10-27", due_date: null, currency: "COP", payment_form: "cash", payment_method: "bank_transfer",
      customer: { document_type: "CC", document_number: "1234567890", name: "Cliente real", email: "cliente@example.com", address: "Calle 1", city: "149", phone: "3001234567", dv: "", type_organization: "person" },
      items: [{ description: "Servicio", quantity: "1", unit_price: "10000", discount_percent: "0", tax_percent: "19" }], notes: "",
    },
    totals,
  };
  const sandboxInvoice: Invoice = {
    ...draft,
    id: "sandbox-only",
    payload: { ...draft.payload, customer: { ...draft.payload.customer, name: "Sandbox only" } },
  };
  let issueCount = 0;
  await page.addInitScript(() => localStorage.setItem("sb-coral-ui-test-auth-token", JSON.stringify({
    access_token: "test-token", refresh_token: "test-refresh", expires_at: Math.floor(Date.now() / 1000) + 3600,
    expires_in: 3600, token_type: "bearer", user: { id: "user-test", aud: "authenticated", email: "test@example.com", app_metadata: {}, user_metadata: {}, created_at: "2026-01-01T00:00:00Z" },
  })));
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    expect(request.headers().authorization).toBe("Bearer test-token");
    if (path === "/me") return route.fulfill({ json: { user_id: "user-test", email: "test@example.com", companies } });
    if (path === "/companies/sandbox-company/invoices") return route.fulfill({ json: { items: [sandboxInvoice] } });
    if (path === "/companies/production-company/invoices" && request.method() === "GET") return route.fulfill({ json: { items: [draft] } });
    if (path === "/companies/production-company/invoices/production-draft" && request.method() === "GET") return route.fulfill({ json: draft });
    if (path === "/companies/production-company/invoices/production-draft" && request.method() === "PATCH") return route.fulfill({ json: { ...draft, payload: request.postDataJSON() } });
    if (path.endsWith("/provider-history")) return route.fulfill({ json: { items: [], page: 1, limit: 50, total: 0 } });
    if (path.endsWith("/calculate")) return route.fulfill({ json: totals });
    if (path.endsWith("/issue")) { issueCount++; return route.fulfill({ status: 202, json: draft }); }
    return route.fulfill({ json: { items: [] } });
  });
  await page.goto("/");
  await expect(page.getByText("Sandbox · pruebas", { exact: true })).toBeVisible();
  await expect(page.getByRole("row", { name: /Sandbox only/ })).toBeVisible();
  await page.getByRole("combobox", { name: "Empresa activa" }).selectOption("production-company");
  await expect(page.getByText("Producción", { exact: true })).toBeVisible();
  await expect(page.getByRole("row", { name: /Sandbox only/ })).toHaveCount(0);
  await expect(page.getByText("Borrador product", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Abrir factura production-draft" }).click();
  await page.getByRole("button", { name: "Guardar y revisar factura" }).click();
  await expect(page.getByText("Emisión no disponible")).toBeVisible();
  await expect(page.getByText("Configura la conexión y resolución de producción en el servidor.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Revisar emisión en producción" })).toHaveCount(0);
  expect(issueCount).toBe(0);
  await page.getByRole("button", { name: "Facturas", exact: true }).click();
  await page.getByRole("button", { name: "Histórico del proveedor" }).click();
  await expect(page.getByText("CONSULTA EXTERNA / SOLO LECTURA")).toBeVisible();
  await expect(page.getByText("Esta consulta no importa registros ni permite emitir o editar.")).toBeVisible();
  expect(issueCount).toBe(0);
});

test("translates issue block codes from the server into readable messages", async ({ page }) => {
  const company = {
    id: "blocked-company", nit: "900123456", dv: "7", legal_name: "Empresa Bloqueada",
    environment: "sandbox", role: "facturador", can_issue: false, issue_block_reason: "falta_resolucion", can_view_provider_history: true,
  };
  const draft: Invoice = {
    id: "blocked-draft", status: "draft", created_at: "2026-10-27",
    payload: {
      issue_date: "2026-10-27", due_date: null, currency: "COP", payment_form: "cash", payment_method: "bank_transfer",
      customer: { document_type: "CC", document_number: "1234567890", name: "Cliente bloqueado", email: "cliente@example.com", address: "Calle 1", city: "149", phone: "3001234567", dv: "", type_organization: "person" },
      items: [{ description: "Servicio", quantity: "1", unit_price: "10000", discount_percent: "0", tax_percent: "19" }], notes: "",
    },
    totals: { subtotal: "10000.00", discount: "0.00", tax: "1900.00", total: "11900.00" },
  };
  await page.addInitScript(() => localStorage.setItem("sb-coral-ui-test-auth-token", JSON.stringify({
    access_token: "test-token", refresh_token: "test-refresh", expires_at: Math.floor(Date.now() / 1000) + 3600,
    expires_in: 3600, token_type: "bearer", user: { id: "user-test", aud: "authenticated", email: "test@example.com", app_metadata: {}, user_metadata: {}, created_at: "2026-01-01T00:00:00Z" },
  })));
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") return route.fulfill({ json: { user_id: "user-test", email: "test@example.com", companies: [company] } });
    if (path === "/companies/blocked-company/invoices") return route.fulfill({ json: { items: [draft] } });
    if (path === "/companies/blocked-company/invoices/blocked-draft") return route.fulfill({ json: draft });
    if (path.endsWith("/calculate")) return route.fulfill({ json: draft.totals });
    return route.fulfill({ json: { items: [] } });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Abrir factura blocked-draft" }).click();
  await page.getByRole("button", { name: "Guardar y revisar factura" }).click();
  await expect(page.getByText("Emisión no disponible")).toBeVisible();
  await expect(page.getByText("Falta configurar la resolución de facturación de esta empresa.")).toBeVisible();
  await expect(page.getByText("falta_resolucion")).toHaveCount(0);
});

test("lets a writer reconcile an invoice stuck while submitting", async ({ page }) => {
  const company = {
    id: "stuck-company", nit: "900123456", dv: "7", legal_name: "Empresa Atascada",
    environment: "sandbox", role: "facturador", can_issue: true, issue_block_reason: null, can_view_provider_history: true,
  };
  const stuck: Invoice = {
    id: "stuck-invoice", status: "submitting", created_at: "2026-10-27",
    payload: {
      issue_date: "2026-10-27", due_date: null, currency: "COP", payment_form: "cash", payment_method: "bank_transfer",
      customer: { document_type: "CC", document_number: "1234567890", name: "Cliente atascado", email: "cliente@example.com", address: "Calle 1", city: "149", phone: "3001234567", dv: "", type_organization: "person" },
      items: [{ description: "Servicio", quantity: "1", unit_price: "10000", discount_percent: "0", tax_percent: "19" }], notes: "",
    },
    totals: { subtotal: "10000.00", discount: "0.00", tax: "1900.00", total: "11900.00" },
  };
  let reconcileCount = 0;
  let issueCount = 0;
  await page.addInitScript(() => localStorage.setItem("sb-coral-ui-test-auth-token", JSON.stringify({
    access_token: "test-token", refresh_token: "test-refresh", expires_at: Math.floor(Date.now() / 1000) + 3600,
    expires_in: 3600, token_type: "bearer", user: { id: "user-test", aud: "authenticated", email: "test@example.com", app_metadata: {}, user_metadata: {}, created_at: "2026-01-01T00:00:00Z" },
  })));
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") return route.fulfill({ json: { user_id: "user-test", email: "test@example.com", companies: [company] } });
    if (path === "/companies/stuck-company/invoices") return route.fulfill({ json: { items: [stuck] } });
    if (path.endsWith("/issue")) issueCount++;
    if (path.endsWith("/reconcile")) {
      reconcileCount++;
      return route.fulfill({ json: { ...stuck, status: "authorized", number: "SETT1" } });
    }
    return route.fulfill({ json: stuck });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Abrir factura stuck-invoice" }).click();
  await page.getByRole("button", { name: "Consultar resultado del proveedor" }).click();
  await expect(page.getByText("El proveedor aceptó esta factura de prueba.", { exact: false })).toBeVisible();
  expect(reconcileCount).toBe(1);
  expect(issueCount).toBe(0);
});

test("formats COP decimal strings exactly, including large totals and cent rounding", () => {
  expect(formatCop("9007199254740993.01")).toBe("$\u00a09.007.199.254.740.993,01");
  expect(formatCop("11900.50")).toBe("$\u00a011.900,5");
  expect(formatCop("999.999")).toBe("$\u00a01.000");
});

test("consulta role can read invoices and provider history without mutation controls", async ({ page }) => {
  const company = {
    id: "consulta-company", nit: "900123456", dv: "7", legal_name: "Empresa Consulta",
    environment: "production", role: "consulta", can_issue: true, can_view_provider_history: true,
  };
  const base: Invoice = {
    id: "consulta-draft", status: "draft", created_at: "2026-10-27",
    payload: {
      issue_date: "2026-10-27", due_date: null, currency: "COP", payment_form: "cash", payment_method: "bank_transfer",
      customer: { document_type: "CC", document_number: "1234567890", name: "Cliente de lectura", email: "cliente@example.com", address: "Calle 1", city: "149", phone: "3001234567", dv: "", type_organization: "person" },
      items: [{ description: "Servicio", quantity: "1", unit_price: "10000", discount_percent: "0", tax_percent: "19" }], notes: "",
    },
    totals: { subtotal: "10000.00", discount: "0.00", tax: "1900.00", total: "11900.00" },
  };
  const unknown: Invoice = { ...base, id: "consulta-unknown", status: "unknown", provider_message: "Pendiente" };
  await page.addInitScript(() => localStorage.setItem("sb-coral-ui-test-auth-token", JSON.stringify({
    access_token: "test-token", refresh_token: "test-refresh", expires_at: Math.floor(Date.now() / 1000) + 3600,
    expires_in: 3600, token_type: "bearer", user: { id: "user-test", aud: "authenticated", email: "test@example.com", app_metadata: {}, user_metadata: {}, created_at: "2026-01-01T00:00:00Z" },
  })));
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") return route.fulfill({ json: { user_id: "user-test", email: "test@example.com", companies: [company] } });
    if (path === "/companies/consulta-company/invoices") return route.fulfill({ json: { items: [base, unknown] } });
    if (path.endsWith("/consulta-draft")) return route.fulfill({ json: base });
    if (path.endsWith("/consulta-unknown")) return route.fulfill({ json: unknown });
    if (path.endsWith("/provider-history")) return route.fulfill({ json: { items: [], page: 1, limit: 50, total: 0 } });
    return route.fulfill({ json: {} });
  });

  await page.goto("/");
  await expect(page.getByRole("button", { name: "Nueva factura" })).toHaveCount(0);
  await page.getByRole("button", { name: "Abrir factura consulta-draft" }).click();
  await expect(page.getByText("Cliente de lectura", { exact: true })).toBeVisible();
  await expect(page.getByText("Tu rol no permite editar borradores ni emitir facturas.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Editar borrador" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Revisar emisión en producción" })).toHaveCount(0);
  await page.getByRole("button", { name: "Facturas", exact: true }).click();
  await page.getByRole("button", { name: "Abrir factura consulta-unknown" }).click();
  await expect(page.getByText("Pendiente", { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Consultar resultado del proveedor" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Actualizar" })).toBeVisible();
  await page.getByRole("button", { name: "Facturas", exact: true }).click();
  await page.getByRole("button", { name: "Histórico del proveedor" }).click();
  await expect(page.getByText("CONSULTA EXTERNA / SOLO LECTURA")).toBeVisible();
});

test("shows why production issue was refused when the token cannot be verified", async ({ page }) => {
  const company = {
    id: "verified-company", nit: "900123456", dv: "8", legal_name: "Empresa Verificada",
    environment: "production", role: "facturador", can_issue: true, issue_block_reason: null, can_view_provider_history: true,
  };
  const draft: Invoice = {
    id: "verified-draft", status: "draft", created_at: "2026-10-27",
    payload: {
      issue_date: "2026-10-27", due_date: null, currency: "COP", payment_form: "cash", payment_method: "bank_transfer",
      customer: { document_type: "CC", document_number: "1234567890", name: "Cliente", email: "cliente@example.com", address: "Calle 1", city: "149", phone: "3001234567", dv: "", type_organization: "person" },
      items: [{ description: "Servicio", quantity: "1", unit_price: "10000", discount_percent: "0", tax_percent: "19" }], notes: "",
    },
    totals: { subtotal: "10000.00", discount: "0.00", tax: "1900.00", total: "11900.00" },
  };
  const detail = "El token guardado pertenece a otro NIT; la factura no se envió. Un administrador debe reemplazarlo.";
  await page.addInitScript(() => localStorage.setItem("sb-coral-ui-test-auth-token", JSON.stringify({
    access_token: "test-token", refresh_token: "test-refresh", expires_at: Math.floor(Date.now() / 1000) + 3600,
    expires_in: 3600, token_type: "bearer", user: { id: "user-test", aud: "authenticated", email: "test@example.com", app_metadata: {}, user_metadata: {}, created_at: "2026-01-01T00:00:00Z" },
  })));
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") return route.fulfill({ json: { user_id: "user-test", email: "test@example.com", companies: [company] } });
    if (path === "/companies/verified-company/invoices") return route.fulfill({ json: { items: [draft] } });
    if (path.endsWith("/issue")) return route.fulfill({ status: 409, json: { code: "token_nit_mismatch", detail } });
    if (path.endsWith("/calculate")) return route.fulfill({ json: draft.totals });
    return route.fulfill({ json: draft });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Abrir factura verified-draft" }).click();
  await page.getByRole("button", { name: "Guardar y revisar factura" }).click();
  await page.getByRole("button", { name: "Revisar emisión en producción" }).click();
  await page.getByRole("button", { name: /Confirmar emisión/ }).click();
  await expect(page.getByText(detail)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Revisa tu factura." })).toBeVisible();
});
