import { expect, test } from "@playwright/test";
import type { Page, Route } from "@playwright/test";

const userId = "11111111-1111-4111-8111-111111111111";
const otherId = "22222222-2222-4222-8222-222222222222";
const companyId = "33333333-3333-4333-8333-333333333333";

const companySummary = (role: string) => ({
  id: companyId,
  nit: "900123456",
  dv: "8",
  legal_name: "Empresa Ficticia SAS",
  environment: "sandbox",
  role,
  can_issue: false,
  issue_block_reason: "falta_token_proveedor",
  can_view_provider_history: false,
});

const failure = (route: Route, status: number, code: string, detail: unknown) =>
  route.fulfill({ status, json: { code, detail } });

async function signIn(page: Page, api: (route: Route, path: string) => Promise<void>) {
  await page.addInitScript(
    (id) =>
      localStorage.setItem(
        "sb-coral-ui-test-auth-token",
        JSON.stringify({
          access_token: "test-token",
          refresh_token: "test-refresh",
          expires_at: Math.floor(Date.now() / 1000) + 3600,
          expires_in: 3600,
          token_type: "bearer",
          user: {
            id,
            aud: "authenticated",
            email: "test@example.com",
            app_metadata: {},
            user_metadata: {},
            created_at: "2026-01-01T00:00:00Z",
          },
        }),
      ),
    userId,
  );
  await page.route("https://coral-ui-test.supabase.co/**", (route) => route.fulfill({ json: {} }));
  await page.route("http://127.0.0.1:8000/**", (route) =>
    api(route, new URL(route.request().url()).pathname),
  );
  await page.goto("/");
}

const me = (route: Route, companies: unknown[]) =>
  route.fulfill({ json: { user_id: userId, email: "test@example.com", companies } });

const fitsMobile = async (page: Page) => {
  await page.setViewportSize({ width: 375, height: 812 });
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
  ).toBe(true);
};

test("the first user creates the company and sees server field errors", async ({ page }) => {
  let companies: unknown[] = [];
  let attempts = 0;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, companies);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" && request.method() === "POST") {
      attempts++;
      const body = request.postDataJSON();
      expect(body).toMatchObject({ nit: "900123456", dv: "8", resolution: null, regime: null });
      if (attempts === 1)
        return failure(route, 422, "validation_failed", [
          { loc: ["body", "nit"], msg: "El NIT no es válido." },
        ]);
      companies = [companySummary("admin")];
      return route.fulfill({ status: 201, json: { id: companyId, ...body } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
  await page.getByRole("textbox", { name: "DV" }).fill("8");
  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(page.getByText("El NIT no es válido.")).toBeVisible();
  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  await expect(page.getByRole("button", { name: "Token Matías" })).toBeVisible();
});

test("a user without company sees the identifier to share and cannot create one", async ({ page }) => {
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, []);
    return route.fulfill({ json: { can_create_company: false } });
  });
  await expect(page.getByRole("heading", { name: "Aún no tienes empresas" })).toBeVisible();
  await expect(page.getByText(userId)).toBeVisible();
  await expect(page.getByRole("button", { name: "Crear empresa" })).toHaveCount(0);
});

test("a biller has no configuration navigation", async ({ page }) => {
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, [companySummary("facturador")]);
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Configuración" })).toHaveCount(0);
});

test("an administrator manages users and sees why the last admin stays", async ({ page }) => {
  const members = [
    { user_id: userId, role: "admin", active: true, email: "test@example.com", name: null },
  ];
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}/users`) {
      if (request.method() === "GET") return route.fulfill({ json: { items: members } });
      const body = request.postDataJSON();
      if (members.some((m) => m.user_id === body.user_id))
        return failure(route, 409, "user_already_member", "Ese usuario ya pertenece a la empresa.");
      members.push({ ...body, active: true });
      return route.fulfill({ status: 201, json: members.at(-1) });
    }
    if (path === `/companies/${companyId}/users/${userId}`)
      return failure(route, 409, "last_active_admin", "La empresa necesita al menos un administrador activo.");
    if (path === `/companies/${companyId}/users/${otherId}`) {
      Object.assign(members[1], request.postDataJSON());
      return route.fulfill({ json: members[1] });
    }
    return route.fulfill({ json: { items: [] } });
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "Usuarios" }).click();
  await page.getByRole("button", { name: "Desactivar a test@example.com" }).click();
  await expect(page.getByRole("alert")).toContainText("al menos un administrador activo");
  await page.getByRole("textbox", { name: "Identificador del usuario" }).fill(otherId);
  await page.getByRole("textbox", { name: "Nombre" }).fill("Persona Facturadora");
  await page.getByRole("button", { name: "Agregar usuario" }).click();
  await expect(page.getByText("Persona Facturadora", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Desactivar a Persona Facturadora" }).click();
  await expect(page.getByRole("button", { name: "Reactivar a Persona Facturadora" })).toBeVisible();
  await page.getByRole("textbox", { name: "Identificador del usuario" }).fill(otherId);
  await page.getByRole("button", { name: "Agregar usuario" }).click();
  await expect(page.getByRole("alert")).toContainText("ya pertenece");
  await fitsMobile(page);
});

test("the provider token is saved, never shown again and deleted after confirmation", async ({ page }) => {
  let status = { configured: false, environment: null as string | null, updated_at: null as string | null };
  let deletions = 0;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}/matias-token`) {
      if (request.method() === "PUT") {
        expect(request.postDataJSON()).toEqual({ token: "token-ficticio", environment: "sandbox" });
        status = { configured: true, environment: "sandbox", updated_at: "2026-12-13T15:00:00Z" };
      }
      if (request.method() === "DELETE") {
        deletions++;
        status = { configured: false, environment: null, updated_at: null };
      }
      return route.fulfill({ json: status });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Token Matías" }).click();
  await expect(page.getByText("No hay token guardado.")).toBeVisible();
  const input = page.getByLabel("Token de Sandbox");
  await expect(input).toHaveAttribute("type", "password");
  await input.fill("token-ficticio");
  await page.getByRole("button", { name: "Guardar token" }).click();
  await expect(page.getByText("Token configurado para Sandbox.")).toBeVisible();
  await expect(page.getByLabel("Nuevo token de Sandbox")).toHaveValue("");
  expect(await page.content()).not.toContain("token-ficticio");

  page.once("dialog", (dialog) => void dialog.dismiss());
  await page.getByRole("button", { name: "Borrar token" }).click();
  expect(deletions).toBe(0);
  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "Borrar token" }).click();
  await expect(page.getByText("No hay token guardado.")).toBeVisible();
  expect(deletions).toBe(1);
  await fitsMobile(page);
});

test("company settings load, save and report a locked environment", async ({ page }) => {
  const company = {
    id: companyId,
    nit: "900123456",
    dv: "8",
    legal_name: "Empresa Ficticia SAS",
    environment: "sandbox",
    regime: null,
    logo_url: null,
    contact_email: null,
    contact_phone: null,
    contact_address: null,
    maticerts_account_id: null,
    resolution: null,
  };
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}`) {
      if (request.method() === "GET") return route.fulfill({ json: company });
      const body = request.postDataJSON();
      if (body.environment === "production")
        return failure(route, 409, "environment_locked", "El ambiente no se puede cambiar.");
      expect(body.resolution).toEqual({
        number: "18760000001",
        prefix: "EJ",
        range_from: 1,
        range_to: 100,
        valid_from: "2026-01-01",
        valid_to: "2027-12-31",
      });
      return route.fulfill({ json: { id: companyId, ...body } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "Empresa", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Razón social" })).toHaveValue("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "Número de resolución" }).fill("18760000001");
  await page.getByRole("textbox", { name: "Prefijo" }).fill("EJ");
  await page.getByRole("spinbutton", { name: "Rango desde" }).fill("1");
  await page.getByRole("spinbutton", { name: "Rango hasta" }).fill("100");
  await page.getByLabel("Vigente desde").fill("2026-01-01");
  await page.getByLabel("Vigente hasta").fill("2027-12-31");
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  await page.getByRole("combobox", { name: "Ambiente" }).selectOption("production");
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.getByRole("alert")).toContainText("no se puede cambiar");
  await fitsMobile(page);
});

test("invoice lines only offer IVA 0, 5 or 19", async ({ page }) => {
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, [companySummary("facturador")]);
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Nueva factura" }).click();
  await expect(page.getByRole("combobox", { name: "IVA %" }).locator("option")).toHaveText([
    "19%",
    "5%",
    "0%",
  ]);
});

const savedToken = {
  configured: true,
  environment: "production",
  updated_at: "2026-12-13T15:00:00Z",
};

test("deleting the token with invoices in flight explains how to unblock it", async ({ page }) => {
  await signIn(page, async (route, path) => {
    if (path === "/me")
      return me(route, [{ ...companySummary("admin"), environment: "production" }]);
    if (path === `/companies/${companyId}/matias-token`) {
      if (route.request().method() === "DELETE")
        return failure(
          route,
          409,
          "invoices_in_flight",
          "Hay facturas en envío o con resultado por confirmar. Concílialas antes de eliminar el token.",
        );
      return route.fulfill({ json: savedToken });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Token Matías" }).click();
  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "Borrar token" }).click();
  await expect(page.getByText("Concílialas antes de eliminar el token.")).toBeVisible();
  await expect(page.getByText("Token configurado para Producción.")).toBeVisible();
  await fitsMobile(page);
  await page.getByRole("button", { name: "Ver facturas para conciliar" }).click();
  await expect(page.getByRole("button", { name: "Ver facturas para conciliar" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: /Facturas de venta/ })).toBeVisible();
});

test("a token that cannot be verified is not reported as saved", async ({ page }) => {
  const rejections = [
    [422, "token_invalid", "Matías rechazó el token. Revisa que esté completo y vigente."],
    [422, "token_nit_mismatch", "El token pertenece a un NIT distinto al de la empresa. No se guardó."],
    [503, "provider_unavailable", "No fue posible verificar el token con Matías. No se guardó."],
  ] as const;
  let attempt = 0;
  await signIn(page, async (route, path) => {
    if (path === "/me")
      return me(route, [{ ...companySummary("admin"), environment: "production" }]);
    if (path === `/companies/${companyId}/matias-token`) {
      if (route.request().method() === "PUT") {
        const [status, code, detail] = rejections[attempt++];
        return failure(route, status, code, detail);
      }
      return route.fulfill({ json: { configured: false, environment: null, updated_at: null } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Token Matías" }).click();
  await expect(page.getByText("Coral confirma con Matías")).toBeVisible();
  await page.getByLabel("Token de Producción").fill("token-ficticio");
  for (const [, , detail] of rejections) {
    await page.getByRole("button", { name: "Guardar token" }).click();
    await expect(page.getByText(detail)).toBeVisible();
    await expect(page.getByText("Token guardado.", { exact: true })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ver facturas para conciliar" })).toHaveCount(0);
  }
  await expect(page.getByText("No hay token guardado.")).toBeVisible();
});
