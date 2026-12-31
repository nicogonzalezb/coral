import { expect, test } from "@playwright/test";
import type { Page, Route } from "@playwright/test";
import { mockNeonAuth } from "./auth-mock";

const userId = "11111111-1111-4111-8111-111111111111";
const companyId = "33333333-3333-4333-8333-333333333333";
const tokenPath = `/companies/${companyId}/matias-token`;
const retryPath = `/companies/${companyId}/matias-connection/retry`;
const secret = "token-secreto-ficticio";

const company = (environment = "sandbox") => ({
  id: companyId,
  nit: "900123456",
  dv: "8",
  legal_name: "Empresa Ficticia SAS",
  environment,
  role: "admin",
  can_issue: false,
  issue_block_reason: "falta_token_proveedor",
});

const pending = {
  configured: false,
  environment: null as string | null,
  updated_at: null as string | null,
  connection_mode: "casa_software",
  casa_software_available: true,
  provisioning_status: "pendiente",
  provisioning_error_code: null as string | null,
  has_client_uuid: false,
};

const connected = {
  ...pending,
  configured: true,
  environment: "sandbox",
  updated_at: "2026-12-13T15:00:00Z",
  provisioning_status: "conectado",
  has_client_uuid: true,
};

const failed = (provisioning_status: string, provisioning_error_code: string) => ({
  ...pending,
  provisioning_status,
  provisioning_error_code,
});

async function signIn(
  page: Page,
  api: (route: Route, path: string) => Promise<void> | undefined,
  environment = "sandbox",
) {
  await mockNeonAuth(page, { authenticated: true, userId });
  await page.route("http://127.0.0.1:8000/**", (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me")
      return (
        api(route, path) ??
        route.fulfill({
          json: { user_id: userId, email: "test@example.com", companies: [company(environment)] },
        })
      );
    return api(route, path) ?? route.fulfill({ json: { items: [] } });
  });
  await page.goto("/");
}

const openConnection = (page: Page) =>
  page.getByRole("button", { name: "Conexión Matías" }).click();

const manualInput = (page: Page) => page.locator('input[name="token"]');

test("an automatic connection shows its environment without asking for a token", async ({ page }) => {
  await signIn(page, (route, path) =>
    path === tokenPath ? route.fulfill({ json: connected }) : undefined,
  );
  await expect(page.getByRole("heading", { name: /Facturas de venta/ })).toBeVisible();
  await expect(page.getByRole("region", { name: "Conexión con Matías" })).toHaveCount(0);
  await openConnection(page);
  await expect(page.getByRole("heading", { name: "Conectado" })).toBeVisible();
  await expect(page.getByText("pruebas (sandbox)")).toBeVisible();
  await expect(manualInput(page)).toBeHidden();
  await expect(page.getByRole("button", { name: "Borrar token" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Reintentar|Conectar ahora/ })).toHaveCount(0);
});

test("a pending connection is completed from the button", async ({ page }) => {
  let status: typeof pending = pending;
  let retries = 0;
  await signIn(page, (route, path) => {
    if (path === tokenPath) return route.fulfill({ json: status });
    if (path === retryPath) {
      expect(route.request().method()).toBe("POST");
      retries++;
      status = connected as typeof pending;
      return route.fulfill({ json: status });
    }
  });
  await page.getByRole("button", { name: "Ir a la conexión con Matías" }).click();
  await expect(page.getByRole("heading", { name: "Conexión pendiente" })).toBeVisible();
  await page.getByRole("button", { name: "Conectar ahora" }).click();
  await expect(page.getByRole("heading", { name: "Conectado" })).toBeVisible();
  await expect(page.getByText("Conexión con Matías lista.")).toBeVisible();
  expect(retries).toBe(1);
});

const failures = [
  ["error_reintentable", "matias_casa_software_no_autenticado", "no aceptó la credencial de Coral"],
  ["error_reintentable", "matias_casa_software_no_autorizado", "no tiene permiso"],
  ["error_reintentable", "matias_proveedor_no_disponible", "Matías no respondió"],
  ["error_reintentable", "matias_limite_solicitudes", "demasiadas solicitudes"],
  ["error_reintentable", "matias_datos_invalidos", "no aceptó los datos de la empresa"],
  [
    "error_reintentable",
    "matias_correo_subcuenta_faltante",
    "Agrega un correo de contacto en «Empresa», guárdalo y luego reintenta",
  ],
  ["error_reintentable", "codigo_desconocido", "Algo falló al conectar"],
  ["error_requiere_revision", "matias_subcuenta_conflicto_nit", "una cuenta con este NIT"],
  ["error_requiere_revision", "matias_subcuenta_inactiva", "está inactiva"],
] as const;

for (const [provisioning, code, message] of failures)
  test(`the failure ${code} is explained and can be retried`, async ({ page }) => {
    await signIn(page, (route, path) => {
      if (path === tokenPath || path === retryPath)
        return route.fulfill({ json: failed(provisioning, code) });
    });
    await openConnection(page);
    await expect(page.getByText(message)).toBeVisible();
    await expect(page.getByText(/empresa (ya )?está guardada/)).toBeVisible();
    await expect(page.getByText(code)).toHaveCount(0);
    await page.getByRole("button", { name: "Reintentar conexión" }).click();
    await expect(page.getByText("la conexión aún no está lista")).toBeVisible();
  });

test("a server error on retry keeps the screen usable", async ({ page }) => {
  await signIn(page, (route, path) => {
    if (path === tokenPath)
      return route.fulfill({
        json: failed("error_reintentable", "matias_proveedor_no_disponible"),
      });
    if (path === retryPath)
      return route.fulfill({
        status: 500,
        json: { code: "internal_error", detail: "Ocurrió un error interno. Intenta de nuevo." },
      });
  });
  await openConnection(page);
  await page.getByRole("button", { name: "Reintentar conexión" }).click();
  await expect(page.getByRole("alert")).toContainText("Ocurrió un error interno");
  await expect(page.getByRole("button", { name: "Reintentar conexión" })).toBeEnabled();
});

test("a server error while reading the state can be retried", async ({ page }) => {
  let healthy = false;
  await signIn(page, (route, path) => {
    if (path === tokenPath)
      return healthy
        ? route.fulfill({ json: connected })
        : route.fulfill({ status: 500, json: { detail: "Ocurrió un error interno." } });
  });
  await openConnection(page);
  await expect(page.getByRole("alert")).toContainText("Ocurrió un error interno");
  healthy = true;
  await page.getByRole("button", { name: "Reintentar" }).click();
  await expect(page.getByRole("heading", { name: "Conectado" })).toBeVisible();
});

for (const [name, status, guide] of [
  ["connected", connected, "quedó conectada con Matías"],
  [
    "failed",
    failed("error_reintentable", "matias_proveedor_no_disponible"),
    "la conexión con Matías falló",
  ],
] as const)
  test(`creating a company with a ${name} connection shows the next step`, async ({ page }) => {
    let companies: unknown[] = [];
    await signIn(page, (route, path) => {
      if (path === "/me")
        return route.fulfill({
          json: { user_id: userId, email: "test@example.com", companies },
        });
      if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
      if (path === "/companies") {
        companies = [company()];
        return route.fulfill({
          status: 201,
          json: { id: companyId, ...route.request().postDataJSON() },
        });
      }
      if (path === tokenPath) return route.fulfill({ json: status });
    });
    await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
    await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
    await page.getByRole("textbox", { name: "DV" }).fill("8");
    await page.getByRole("button", { name: "Crear empresa" }).click();
    const region = page.getByRole("region", { name: "Conexión con Matías" });
    await expect(region).toContainText(guide);
    await region.getByRole("button", { name: "Ir a la conexión con Matías" }).click();
    await expect(page.getByRole("heading", { name: "Conexión con Matías." })).toBeVisible();
  });

test("without the platform connection the own token is requested for the right environment", async ({ page }) => {
  await signIn(
    page,
    (route, path) =>
      path === tokenPath
        ? route.fulfill({
            json: {
              ...pending,
              connection_mode: "manual",
              casa_software_available: false,
              provisioning_status: "no_aplica",
            },
          })
        : undefined,
    "production",
  );
  await openConnection(page);
  await expect(page.getByText("Debe ser del ambiente de producción.")).toBeVisible();
  await expect(manualInput(page)).toBeVisible();
  await expect(page.getByText("Coral crea y administra")).toHaveCount(0);
});

test("a token saved through the advanced option never shows up again", async ({ page }) => {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  let status: Record<string, unknown> = connected;
  await signIn(page, (route, path) => {
    if (path !== tokenPath) return;
    if (route.request().method() === "PUT") {
      expect(route.request().postDataJSON()).toEqual({ token: secret, environment: "sandbox" });
      status = { ...connected, connection_mode: "manual", provisioning_status: "no_aplica" };
    }
    return route.fulfill({ json: status });
  });
  await openConnection(page);
  await page.getByText("Opción avanzada").click();
  await manualInput(page).fill(secret);
  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "Guardar token" }).click();
  await expect(page.getByText("Token configurado para Sandbox.")).toBeVisible();
  await expect(manualInput(page)).toHaveValue("");
  expect(await page.content()).not.toContain(secret);
  const stored = await page.evaluate(() =>
    JSON.stringify([{ ...localStorage }, { ...sessionStorage }]),
  );
  expect(stored).not.toContain(secret);
  expect(logged.join("\n")).not.toContain(secret);
});
