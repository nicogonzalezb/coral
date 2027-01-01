import { expect, test } from "@playwright/test";
import type { Page, Route } from "@playwright/test";
import { mockNeonAuth } from "./auth-mock";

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

const ownTokenFields = {
  connection_mode: "manual",
  casa_software_available: false,
  provisioning_status: "no_aplica",
  provisioning_error_code: null,
  has_client_uuid: false,
};

const failure = (route: Route, status: number, code: string, detail: unknown) =>
  route.fulfill({ status, json: { code, detail } });

async function signIn(page: Page, api: (route: Route, path: string) => Promise<void>) {
  await mockNeonAuth(page, { authenticated: true, userId });
  await page.route("http://127.0.0.1:8000/**", (route) =>
    api(route, new URL(route.request().url()).pathname),
  );
  await page.goto("/");
}

const regimeCatalog = {
  items: [
    { code: "48", description: "Impuesto sobre las ventas – IVA" },
    { code: "49", description: "No responsable de IVA" },
  ],
};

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
  await expect(page.getByRole("button", { name: "Conexión Matías" })).toBeVisible();
});

for (const refreshFails of [false, true]) {
  test(`the creation form stays disabled until the refresh ${refreshFails ? "fails" : "ends"}`, async ({
    page,
  }) => {
    let created = false;
    let refreshing = false;
    let release = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    await signIn(page, async (route, path) => {
      const request = route.request();
      if (path === "/me") {
        if (!created) return me(route, []);
        refreshing = true;
        await released;
        return refreshFails
          ? failure(route, 500, "internal_error", "Falla ficticia al actualizar.")
          : me(route, [companySummary("admin")]);
      }
      if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
      if (path === "/companies" && request.method() === "POST") {
        created = true;
        return route.fulfill({ status: 201, json: { id: companyId, ...request.postDataJSON() } });
      }
      return route.fulfill({ json: { items: [] } });
    });
    const legalName = page.getByRole("textbox", { name: "Razón social" });
    await legalName.fill("Empresa Ficticia SAS");
    await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
    await page.getByRole("textbox", { name: "DV" }).fill("8");
    await page.getByRole("button", { name: "Crear empresa" }).click();
    await expect.poll(() => refreshing).toBe(true);
    await expect(page.getByText("Empresa guardada.")).toBeVisible();
    await expect(legalName).toBeDisabled();
    await expect(page.getByRole("button", { name: "Guardando…" })).toBeDisabled();
    release();
    if (refreshFails) {
      await expect(page.getByText("Falla ficticia al actualizar.")).toBeVisible();
      await expect(legalName).toBeEnabled();
    } else {
      await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
    }
  });
}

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
  let status = { ...ownTokenFields, configured: false, environment: null as string | null, updated_at: null as string | null };
  let deletions = 0;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}/matias-token`) {
      if (request.method() === "PUT") {
        expect(request.postDataJSON()).toEqual({ token: "token-ficticio", environment: "sandbox" });
        status = { ...ownTokenFields, configured: true, environment: "sandbox", updated_at: "2026-12-13T15:00:00Z" };
      }
      if (request.method() === "DELETE") {
        deletions++;
        status = { ...ownTokenFields, configured: false, environment: null, updated_at: null };
      }
      return route.fulfill({ json: status });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Conexión Matías" }).click();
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
  ...ownTokenFields,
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
  await page.getByRole("button", { name: "Conexión Matías" }).click();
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
      return route.fulfill({
        json: { ...ownTokenFields, configured: false, environment: null, updated_at: null },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Conexión Matías" }).click();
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

const regimeHelpPattern = /DIAN.*IVA.*RUT.*contador.*responsabilidades fiscales/i;

test("regime help opens with keyboard, closes with Escape and preserves data when creating a company", async ({
  page,
}) => {
  let postCompaniesCount = 0;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/catalogs/accounting-regimes")
      return route.fulfill({ json: regimeCatalog });
    if (path === "/me") return me(route, []);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" && request.method() === "POST") {
      postCompaniesCount++;
      return route.fulfill({ status: 201, json: { id: companyId, ...request.postDataJSON() } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();
  const legalNameInput = page.getByRole("textbox", { name: "Razón social" });
  const regimeInput = page.getByRole("combobox", { name: "Régimen" });
  const emailInput = page.getByRole("textbox", { name: "Correo de contacto" });
  const helpButton = page.getByRole("button", { name: "Información sobre Régimen" });
  const helpText = page.getByText(regimeHelpPattern);

  await legalNameInput.fill("Empresa Ficticia SAS");
  await regimeInput.selectOption("48");

  await expect(helpButton).toHaveAttribute("type", "button");
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  await expect(helpButton).not.toHaveAttribute("aria-controls", /.+/);
  await expect(regimeInput).not.toHaveAttribute("aria-describedby", /.+/);
  await expect(page.locator("label button")).toHaveCount(0);
  expect(await helpButton.evaluate((el) => el.closest("label") === null)).toBe(true);
  await expect(helpText).toHaveCount(0);

  const buttonBox = await helpButton.boundingBox();
  expect(buttonBox).not.toBeNull();
  expect(buttonBox!.width).toBeGreaterThanOrEqual(24);
  expect(buttonBox!.height).toBeGreaterThanOrEqual(24);

  const regimeBox = await regimeInput.boundingBox();
  const emailBox = await emailInput.boundingBox();
  expect(regimeBox).not.toBeNull();
  expect(emailBox).not.toBeNull();
  expect(Math.abs(regimeBox!.y - emailBox!.y)).toBeLessThanOrEqual(1);

  await helpButton.click();
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  const controlsId = await helpButton.getAttribute("aria-controls");
  expect(controlsId).toBeTruthy();
  await expect(regimeInput).toHaveAttribute("aria-describedby", controlsId!);
  await expect(page.locator(`[id="${controlsId}"]`)).toBeVisible();
  await expect(helpText).toBeVisible();

  await helpText.click();
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  await expect(helpText).toBeVisible();

  await page.getByRole("heading", { name: "Crea tu empresa." }).click();
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  await expect(helpButton).not.toHaveAttribute("aria-controls", /.+/);
  await expect(regimeInput).not.toHaveAttribute("aria-describedby", /.+/);
  await expect(helpText).toHaveCount(0);

  await helpButton.focus();
  await page.keyboard.press("Enter");
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  await expect(helpText).toBeVisible();

  await page.keyboard.press("Escape");
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  await expect(helpText).toHaveCount(0);
  await expect(helpButton).toBeFocused();

  await page.keyboard.press("Space");
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  await expect(helpText).toBeVisible();

  await legalNameInput.focus();
  await page.keyboard.press("Escape");
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  await expect(helpText).toHaveCount(0);
  await expect(legalNameInput).toBeFocused();

  expect(postCompaniesCount).toBe(0);
  await expect(legalNameInput).toHaveValue("Empresa Ficticia SAS");
  await expect(regimeInput).toHaveValue("48");
});

test("regime help works when editing an existing company without submitting", async ({ page }) => {
  let putCompaniesCount = 0;
  const company = {
    id: companyId,
    nit: "900123456",
    dv: "8",
    legal_name: "Empresa Ficticia SAS",
    environment: "sandbox",
    regime: "No responsable de IVA",
    logo_url: null,
    contact_email: null,
    contact_phone: null,
    contact_address: null,
    maticerts_account_id: null,
    resolution: null,
  };
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/catalogs/accounting-regimes")
      return route.fulfill({ json: regimeCatalog });
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}`) {
      if (request.method() === "GET") return route.fulfill({ json: company });
      if (request.method() === "PUT") {
        putCompaniesCount++;
        return route.fulfill({ json: { id: companyId, ...request.postDataJSON() } });
      }
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Empresa", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Datos de la empresa." })).toBeVisible();

  const regimeInput = page.getByRole("combobox", { name: "Régimen" });
  const helpButton = page.getByRole("button", { name: "Información sobre Régimen" });
  const helpText = page.getByText(regimeHelpPattern);

  await expect(regimeInput).toHaveValue("No responsable de IVA");
  await regimeInput.selectOption("48");
  await expect(helpButton).toHaveAttribute("type", "button");
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  expect(await helpButton.evaluate((el) => el.closest("label") === null)).toBe(true);

  await helpButton.focus();
  await page.keyboard.press("Enter");
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  await expect(helpText).toBeVisible();

  await page.keyboard.press("Escape");
  await expect(helpButton).toHaveAttribute("aria-expanded", "false");
  await expect(helpText).toHaveCount(0);

  expect(putCompaniesCount).toBe(0);
  await expect(regimeInput).toHaveValue("48");
});

test.describe("regime help on touch devices", () => {
  test.use({ hasTouch: true });

  test("regime help toggles with tap on mobile without horizontal overflow or submitting", async ({
    page,
  }) => {
    let postCompaniesCount = 0;
    await signIn(page, async (route, path) => {
      const request = route.request();
      if (path === "/catalogs/accounting-regimes")
      return route.fulfill({ json: regimeCatalog });
    if (path === "/me") return me(route, []);
      if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
      if (path === "/companies" && request.method() === "POST") {
        postCompaniesCount++;
        return route.fulfill({ status: 201, json: { id: companyId, ...request.postDataJSON() } });
      }
      return route.fulfill({ json: { items: [] } });
    });
    await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();

    const legalNameInput = page.getByRole("textbox", { name: "Razón social" });
    const regimeInput = page.getByRole("combobox", { name: "Régimen" });
    const helpButton = page.getByRole("button", { name: "Información sobre Régimen" });
    const helpText = page.getByText(regimeHelpPattern);

    await legalNameInput.fill("Empresa Ficticia SAS");
    await regimeInput.selectOption("48");

    await helpButton.tap();
    await expect(helpButton).toHaveAttribute("aria-expanded", "true");
    await expect(helpText).toBeVisible();
    await fitsMobile(page);

    const mobileBox = await helpButton.boundingBox();
    expect(mobileBox).not.toBeNull();
    expect(mobileBox!.width).toBeGreaterThanOrEqual(44);
    expect(mobileBox!.height).toBeGreaterThanOrEqual(44);

    await page.getByRole("heading", { name: "Crea tu empresa." }).tap();
    await expect(helpButton).toHaveAttribute("aria-expanded", "false");
    await expect(helpText).toHaveCount(0);

    await helpButton.tap();
    await expect(helpButton).toHaveAttribute("aria-expanded", "true");
    await expect(helpText).toBeVisible();

    await helpButton.tap();
    await expect(helpButton).toHaveAttribute("aria-expanded", "false");
    await expect(helpText).toHaveCount(0);

    await helpButton.tap();
    await expect(helpButton).toHaveAttribute("aria-expanded", "true");
    await expect(helpText).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(helpButton).toHaveAttribute("aria-expanded", "false");
    await expect(helpText).toHaveCount(0);

    expect(postCompaniesCount).toBe(0);
    await expect(legalNameInput).toHaveValue("Empresa Ficticia SAS");
    await expect(regimeInput).toHaveValue("48");
  });
});

test("submitting while regime help is open succeeds on the first click", async ({ page }) => {
  let companies: unknown[] = [];
  let postCompaniesCount = 0;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, companies);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" && request.method() === "POST") {
      postCompaniesCount++;
      const body = request.postDataJSON();
      companies = [companySummary("admin")];
      return route.fulfill({ status: 201, json: { id: companyId, ...body } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
  await page.getByRole("textbox", { name: "DV" }).fill("8");

  const helpButton = page.getByRole("button", { name: "Información sobre Régimen" });
  await helpButton.click();
  await expect(helpButton).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByText(regimeHelpPattern)).toBeVisible();

  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(postCompaniesCount).toBe(1);
});

const sandboxStart = /Tu empresa empieza en el ambiente de pruebas.*sin emitir facturas con validez fiscal.*habilitación ante la DIAN.*producción.*DIAN es simulada/i;
const sandboxCurrent = /Tu empresa está en el ambiente de pruebas.*sin emitir facturas con validez fiscal.*habilitación ante la DIAN.*producción.*DIAN es simulada/i;
const productionCurrent = /Tu empresa está en el ambiente de producción.*facturas que emitas son reales.*validez fiscal/i;

const environmentNotice = (page: Page) =>
  page.getByRole("region", { name: "Ambiente de la empresa" });

const expectNoticeBeforeFirstField = async (page: Page) => {
  const notice = environmentNotice(page);
  const firstField = page.locator("form input, form select").first();
  await expect(notice).toBeVisible();
  const noticeBox = await notice.boundingBox();
  const fieldBox = await firstField.boundingBox();
  expect(noticeBox!.y + noticeBox!.height).toBeLessThanOrEqual(fieldBox!.y);
};

const openNewCompany = async (page: Page) => {
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, []);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();
};

const openSavedCompany = async (page: Page, environment: "sandbox" | "production") => {
  const company = {
    id: companyId,
    nit: "900123456",
    dv: "8",
    legal_name: "Empresa Ficticia SAS",
    environment,
    regime: null,
    logo_url: null,
    contact_email: null,
    contact_phone: null,
    contact_address: null,
    maticerts_account_id: null,
    resolution: null,
  };
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, [{ ...companySummary("admin"), environment }]);
    if (path === `/companies/${companyId}`) return route.fulfill({ json: company });
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Empresa", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Datos de la empresa." })).toBeVisible();
};

test("creating a company explains the test environment before the first field", async ({ page }) => {
  await openNewCompany(page);
  await expect(environmentNotice(page)).toHaveText(sandboxStart);
  await expectNoticeBeforeFirstField(page);
});

test("creating a company offers no production option and sends sandbox", async ({ page }) => {
  let companies: unknown[] = [];
  let sent: Record<string, unknown> | undefined;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, companies);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" && request.method() === "POST") {
      sent = request.postDataJSON();
      companies = [companySummary("admin")];
      return route.fulfill({ status: 201, json: { id: companyId, ...sent } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await expect(page.getByRole("heading", { name: "Crea tu empresa." })).toBeVisible();
  await expect(environmentNotice(page)).toHaveText(sandboxStart);
  await expect(page.getByRole("combobox", { name: "Ambiente" })).toHaveCount(0);
  await expect(page.getByRole("option", { name: "Producción" })).toHaveCount(0);
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
  await page.getByRole("textbox", { name: "DV" }).fill("8");
  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(sent?.environment).toBe("sandbox");
});

test("editing a sandbox company says it is in the test environment", async ({ page }) => {
  await openSavedCompany(page, "sandbox");
  await expect(environmentNotice(page)).toHaveText(sandboxCurrent);
  await expectNoticeBeforeFirstField(page);
  await page.getByRole("combobox", { name: "Ambiente" }).selectOption("production");
  await expect(environmentNotice(page)).toHaveText(sandboxCurrent);
});

test("editing a production company never says it is in the test environment", async ({ page }) => {
  await openSavedCompany(page, "production");
  await expect(environmentNotice(page)).toHaveText(productionCurrent);
  await expect(environmentNotice(page)).not.toContainText("pruebas");
  await expectNoticeBeforeFirstField(page);
  await page.getByRole("combobox", { name: "Ambiente" }).selectOption("sandbox");
  await expect(environmentNotice(page)).toHaveText(productionCurrent);
});

test("the environment notice fits a mobile screen before the first field", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openNewCompany(page);
  await expect(environmentNotice(page)).toHaveText(sandboxStart);
  await expectNoticeBeforeFirstField(page);
  await fitsMobile(page);
});

const certificateNoticeText =
  "Para emitir facturas reales en producción necesitas un certificado digital de firma real y vigente, a nombre del NIT de tu empresa. El certificado de prueba es distinto: se asigna automáticamente para ensayar y no sirve para facturas reales.";

const expectCertificateNotice = async (page: Page) => {
  const notice = environmentNotice(page);
  await expect(notice.getByText(certificateNoticeText)).toBeVisible();
  await expect(notice).not.toContainText(/MATICERTS|cuenta de certificados/i);
};

test("creating a company explains the test and real certificates", async ({ page }) => {
  await openNewCompany(page);
  await expectCertificateNotice(page);
});

for (const environment of ["sandbox", "production"] as const) {
  test(`a ${environment} company explains the test and real certificates`, async ({ page }) => {
    await openSavedCompany(page, environment);
    await expectCertificateNotice(page);
  });
}

const certificateHelpText =
  "Es el número de tu cuenta en MATICERTS, el servicio con el que se obtiene el certificado digital para firmar facturas. No es el certificado en sí. Puedes dejar este campo vacío y completarlo más adelante, antes de necesitarlo para facturar en producción.";

const advancedOptions = (page: Page) => ({
  section: page.locator("details.advanced-options"),
  summary: page.locator("summary", { hasText: "Opciones avanzadas" }),
  input: page.locator('input[name="maticerts_account_id"]'),
  help: page.getByText(certificateHelpText),
});

const fillRequiredCompanyFields = async (page: Page) => {
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
  await page.getByRole("textbox", { name: "DV" }).fill("8");
};

test("advanced options start closed and open with mouse and keyboard", async ({ page }) => {
  await openNewCompany(page);
  const { section, summary, input, help } = advancedOptions(page);
  await expect(summary).toBeVisible();
  await expect(section).not.toHaveAttribute("open");
  await expect(input).toBeHidden();
  await expect(help).toBeHidden();

  await summary.click();
  await expect(input).toBeVisible();
  await expect(input).toHaveAccessibleName("Cuenta de certificados (número)");
  await expect(input).toHaveAccessibleDescription(certificateHelpText);
  await expect(help).toBeVisible();
  await summary.click();
  await expect(input).toBeHidden();

  await summary.focus();
  await page.keyboard.press("Enter");
  await expect(input).toBeVisible();
  await page.keyboard.press("Space");
  await expect(input).toBeHidden();
});

test.describe("advanced options on touch devices", () => {
  test.use({ hasTouch: true });

  test("advanced options toggle with tap without horizontal overflow", async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 812 });
    await openNewCompany(page);
    const { summary, input } = advancedOptions(page);
    await summary.tap();
    await expect(input).toBeVisible();
    await fitsMobile(page);
    await summary.tap();
    await expect(input).toBeHidden();
  });
});

test("creating a company without opening advanced options sends no certificate account", async ({
  page,
}) => {
  let companies: unknown[] = [];
  let sent: Record<string, unknown> | undefined;
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, companies);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" && request.method() === "POST") {
      sent = request.postDataJSON();
      companies = [companySummary("admin")];
      return route.fulfill({ status: 201, json: { id: companyId, ...sent } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await fillRequiredCompanyFields(page);
  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(sent?.maticerts_account_id).toBeNull();
});

test("editing a company keeps its certificate account while the section is closed", async ({
  page,
}) => {
  const sent: Record<string, unknown>[] = [];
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
    maticerts_account_id: 4321,
    resolution: null,
  };
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}`) {
      if (request.method() === "GET") return route.fulfill({ json: company });
      sent.push(request.postDataJSON());
      return route.fulfill({ json: { id: companyId, ...request.postDataJSON() } });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Empresa", exact: true }).click();
  const { summary, input } = advancedOptions(page);
  await expect(input).toBeVisible();
  await expect(input).toHaveValue("4321");
  await summary.click();
  await expect(input).toBeHidden();
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Renombrada SAS");
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(sent).toHaveLength(1);
  expect(sent[0]).toMatchObject({
    legal_name: "Empresa Renombrada SAS",
    maticerts_account_id: 4321,
  });
  await expect(input).toBeHidden();
});

test("a server error on the certificate account opens the section and shows it", async ({
  page,
}) => {
  const message = "La cuenta de certificados debe ser un número positivo.";
  await signIn(page, async (route, path) => {
    if (path === "/me") return me(route, []);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies")
      return failure(route, 422, "validation_failed", [
        { loc: ["body", "maticerts_account_id"], msg: message },
      ]);
    return route.fulfill({ json: { items: [] } });
  });
  await fillRequiredCompanyFields(page);
  const { summary, input } = advancedOptions(page);
  await summary.click();
  await input.fill("-5");
  await summary.click();
  await expect(input).toBeHidden();
  for (let attempt = 0; attempt < 2; attempt++) {
    await page.getByRole("button", { name: "Crear empresa" }).click();
    await expect(input).toBeVisible();
    await expect(page.getByText(message)).toBeVisible();
    await expect(input).toHaveValue("-5");
    await summary.click();
    await expect(input).toBeHidden();
  }
});

test("an invalid certificate account hidden in the closed section reopens it", async ({ page }) => {
  await openNewCompany(page);
  await fillRequiredCompanyFields(page);
  const { summary, input } = advancedOptions(page);
  await summary.click();
  await input.pressSequentially("1e");
  await summary.click();
  await expect(input).toBeHidden();
  await page.getByRole("button", { name: "Crear empresa" }).click();
  await expect(input).toBeVisible();
  await expect(input).toBeFocused();
});

const openRegimeForm = async (
  page: Page,
  { regime, catalogFails = false }: { regime?: string | null; catalogFails?: boolean },
) => {
  const editing = regime !== undefined;
  const sent: Record<string, unknown>[] = [];
  const company = {
    id: companyId,
    nit: "900123456",
    dv: "8",
    legal_name: "Empresa Ficticia SAS",
    environment: "sandbox",
    regime: regime ?? null,
    logo_url: null,
    contact_email: null,
    contact_phone: null,
    contact_address: null,
    maticerts_account_id: null,
    resolution: null,
  };
  await signIn(page, async (route, path) => {
    const request = route.request();
    if (path === "/catalogs/accounting-regimes")
      return catalogFails
        ? failure(route, 503, "provider_unavailable", "No disponible.")
        : route.fulfill({ json: regimeCatalog });
    if (path === "/me") return me(route, editing ? [companySummary("admin")] : []);
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (request.method() === "POST" || request.method() === "PUT") {
      const body = request.postDataJSON();
      sent.push(body);
      return route.fulfill({ json: { id: companyId, ...body } });
    }
    if (path === `/companies/${companyId}`) return route.fulfill({ json: company });
    return route.fulfill({ json: { items: [] } });
  });
  if (editing) await page.getByRole("button", { name: "Empresa", exact: true }).click();
  else {
    await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
    await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
    await page.getByRole("textbox", { name: "DV" }).fill("8");
  }
  const select = page.getByRole("combobox", { name: "Régimen" });
  const save = async () => {
    const count = sent.length;
    await page.getByRole("button", { name: editing ? "Guardar cambios" : "Crear empresa" }).click();
    await expect.poll(() => sent.length).toBe(count + 1);
    return sent[count];
  };
  return { select, save };
};

const regimeLoadError = /No se pudieron cargar las opciones de régimen/;

test("regime offers only the empty value and the catalog options", async ({ page }) => {
  const { select } = await openRegimeForm(page, {});
  await expect(select.locator("option")).toHaveText([
    "Sin especificar",
    "Impuesto sobre las ventas – IVA",
    "No responsable de IVA",
  ]);
  await expect(select).toHaveValue("");
  await expect(page.getByRole("textbox", { name: "Régimen" })).toHaveCount(0);
  await expect(page.getByText(regimeLoadError)).toHaveCount(0);
});

test("creating a company sends the selected regime code", async ({ page }) => {
  const { select, save } = await openRegimeForm(page, {});
  await select.selectOption({ label: "No responsable de IVA" });
  expect(await save()).toMatchObject({ regime: "49" });
});

test("creating a company with an empty regime sends null", async ({ page }) => {
  const { select, save } = await openRegimeForm(page, {});
  await select.selectOption("48");
  await select.selectOption("");
  expect(await save()).toMatchObject({ regime: null });
});

test("editing a company with a catalog regime selects it and can clear it", async ({ page }) => {
  const { select, save } = await openRegimeForm(page, { regime: "49" });
  await expect(select).toHaveValue("49");
  await expect(select.locator("option")).toHaveCount(3);
  await select.selectOption("");
  expect(await save()).toMatchObject({ regime: null });
});

test("a previous regime is kept exactly when other data is saved", async ({ page }) => {
  const previous = "  Régimen común anterior ";
  const { select, save } = await openRegimeForm(page, { regime: previous });
  await expect(select.locator("option")).toHaveCount(4);
  await expect(select.locator("option:checked")).toHaveText(
    "Valor anterior: Régimen común anterior",
  );
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Actualizada SAS");
  expect(await save()).toMatchObject({
    legal_name: "Empresa Actualizada SAS",
    regime: previous,
  });
});

for (const [action, choice, expected] of [
  ["changed", "48", "48"],
  ["cleared", "", null],
] as const) {
  test(`a previous regime can be ${action}`, async ({ page }) => {
    const { select, save } = await openRegimeForm(page, { regime: "Régimen común anterior" });
    await expect(select.locator("option")).toHaveCount(4);
    await select.selectOption(choice);
    expect(await save()).toMatchObject({ regime: expected });
    await expect(page.getByText("Empresa guardada.")).toBeVisible();
    await expect(select.locator("option")).toHaveCount(3);
  });
}

for (const regime of ["49", "Régimen común anterior"]) {
  test(`a catalog failure keeps the regime ${regime} and allows saving`, async ({ page }) => {
    const { select, save } = await openRegimeForm(page, { regime, catalogFails: true });
    await expect(page.getByText(regimeLoadError)).toBeVisible();
    await expect(select).toHaveValue(regime);
    await expect(select.locator("option:checked")).toHaveText(`Valor actual: ${regime}`);
    await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Actualizada SAS");
    expect(await save()).toMatchObject({ legal_name: "Empresa Actualizada SAS", regime });
  });
}

test("a catalog failure still allows creating a company without regime", async ({ page }) => {
  const { select, save } = await openRegimeForm(page, { catalogFails: true });
  await expect(page.getByText(regimeLoadError)).toBeVisible();
  await expect(select.locator("option")).toHaveText(["Sin especificar"]);
  expect(await save()).toMatchObject({ regime: null });
});

const productionRegimes = {
  items: [
    { code: "48", description: "Opción común en producción" },
    { code: "77", description: "Opción exclusiva de producción" },
  ],
};

async function openCompanyWithCatalogs(page: Page) {
  const requested: string[] = [];
  let releaseProduction = () => {};
  const productionReady = new Promise<void>((resolve) => (releaseProduction = resolve));
  await signIn(page, async (route, path) => {
    if (path === "/catalogs/accounting-regimes") {
      const environment = new URL(route.request().url()).searchParams.get("environment") ?? "";
      requested.push(environment);
      if (environment !== "production") return route.fulfill({ json: regimeCatalog });
      await productionReady;
      return route.fulfill({ json: productionRegimes });
    }
    if (path === "/me") return me(route, [companySummary("admin")]);
    if (path === `/companies/${companyId}`)
      return route.fulfill({
        json: {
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
          credit_note_resolution: null,
          debit_note_resolution: null,
        },
      });
    return route.fulfill({ json: { items: [] } });
  });
  await page.getByRole("button", { name: "Empresa", exact: true }).click();
  return {
    requested,
    releaseProduction,
    environment: page.getByRole("combobox", { name: "Ambiente" }),
    regime: page.getByRole("combobox", { name: "Régimen" }),
  };
}

const sandboxOptions = [
  "Sin especificar",
  ...regimeCatalog.items.map(({ description }) => description),
];

test("changing the environment loads its own regime options", async ({ page }) => {
  const form = await openCompanyWithCatalogs(page);
  await expect(form.regime.locator("option")).toHaveText(sandboxOptions);
  await form.regime.selectOption("49");
  await form.environment.selectOption("production");
  await expect(form.regime.locator("option")).toHaveText(["Sin especificar", "Valor actual: 49"]);
  form.releaseProduction();
  await expect(form.regime.locator("option")).toHaveText([
    "Sin especificar",
    "No disponible en este ambiente: 49",
    "Opción común en producción",
    "Opción exclusiva de producción",
  ]);
  await expect(form.regime).toHaveValue("49");
  await form.regime.selectOption("77");
  await expect(form.regime.locator("option")).toHaveCount(3);
  expect(form.requested.at(-1)).toBe("production");
});

test("a late catalog from another environment is discarded", async ({ page }) => {
  const form = await openCompanyWithCatalogs(page);
  await expect(form.regime.locator("option")).toHaveText(sandboxOptions);
  await form.environment.selectOption("production");
  await expect.poll(() => form.requested.at(-1)).toBe("production");
  await form.environment.selectOption("sandbox");
  await expect(form.regime.locator("option")).toHaveText(sandboxOptions);
  const late = page.waitForResponse((response) => response.url().includes("environment=production"));
  form.releaseProduction();
  await (await late).finished();
  await page.waitForLoadState("networkidle");
  await expect(form.regime.locator("option")).toHaveText(sandboxOptions);
});
