import { expect, test } from "@playwright/test";
import { mockNeonAuth } from "./auth-mock";

const company = {
  id: "company-auth",
  nit: "900123456",
  dv: "7",
  legal_name: "Empresa Auth SAS",
  environment: "sandbox",
  role: "admin",
  can_issue: true,
  issue_block_reason: null,
  can_view_provider_history: true,
};

test("login rejects invalid credentials and sends JWT from /token rather than session token", async ({
  page,
}) => {
  const opaqueSessionToken = "opaque-session-token-never-bearer";
  const realJwt = "eyJhbGciOiJFZERTQSJ9.eyJzdWIiOiJ1c2VyLXRlc3QifQ.sig1";
  const auth = await mockNeonAuth(page, {
    authenticated: false,
    sessionToken: opaqueSessionToken,
    jwt: realJwt,
    validPassword: "clave-correcta-1",
  });

  const authHeaders: string[] = [];
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const header = route.request().headers().authorization ?? "";
    authHeaders.push(header);
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();

  await page.getByLabel("Correo electrónico").fill("test@example.com");
  await page.getByLabel("Contraseña").fill("clave-incorrecta");
  await page.getByRole("button", { name: "Ingresar" }).click();

  await expect(page.getByRole("alert")).toHaveText(
    "No pudimos iniciar sesión. Revisa tu correo y contraseña.",
  );
  expect(authHeaders).toHaveLength(0);

  await page.getByLabel("Contraseña").fill("clave-correcta-1");
  await page.getByRole("button", { name: "Ingresar" }).click();

  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(auth.counts.signIn).toBe(2);
  expect(auth.counts.token).toBeGreaterThanOrEqual(1);
  expect(authHeaders.length).toBeGreaterThanOrEqual(1);
  for (const header of authHeaders) {
    expect(header).toBe(`Bearer ${realJwt}`);
    expect(header).not.toContain(opaqueSessionToken);
  }
});

test("reloading the page restores the session via get-session", async ({ page }) => {
  const auth = await mockNeonAuth(page, { authenticated: true });
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  const getSessionBeforeReload = auth.counts.getSession;

  await page.reload();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(auth.counts.getSession).toBeGreaterThan(getSessionBeforeReload);
});

test("signing out calls sign-out and returns to the login screen", async ({ page }) => {
  const auth = await mockNeonAuth(page, { authenticated: true });
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") {
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();

  await page.getByRole("button", { name: "Cerrar sesión" }).click();
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();
  expect(auth.counts.signOut).toBe(1);
  expect(auth.isAuthenticated()).toBe(false);
});

test("refreshes JWT once on API 401 and retries successfully", async ({ page }) => {
  let tokenIndex = 0;
  const tokens = ["jwt-expired-1", "jwt-fresh-2"];
  const auth = await mockNeonAuth(page, {
    authenticated: true,
    jwt: () => tokens[Math.min(tokenIndex++, tokens.length - 1)],
  });

  const meAuthHeaders: string[] = [];
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    const header = route.request().headers().authorization ?? "";
    if (path === "/me") {
      meAuthHeaders.push(header);
      if (header === "Bearer jwt-expired-1") {
        return route.fulfill({
          status: 401,
          json: { detail: "Token expirado." },
        });
      }
      return route.fulfill({
        json: { user_id: "user-test", email: "test@example.com", companies: [company] },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(meAuthHeaders).toEqual(["Bearer jwt-expired-1", "Bearer jwt-fresh-2"]);
  expect(auth.counts.token).toBe(2);
});

test("clears session and signs out once when retried request still returns 401", async ({
  page,
}) => {
  let tokenIndex = 0;
  const tokens = ["jwt-invalid-1", "jwt-invalid-2"];
  const auth = await mockNeonAuth(page, {
    authenticated: true,
    jwt: () => tokens[Math.min(tokenIndex++, tokens.length - 1)],
  });

  let meCalls = 0;
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/me") {
      meCalls++;
      return route.fulfill({
        status: 401,
        json: { detail: "Sesión no válida." },
      });
    }
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();
  expect(meCalls).toBe(2);
  expect(auth.counts.token).toBe(2);
  expect(auth.counts.signOut).toBe(1);
  expect(auth.isAuthenticated()).toBe(false);
});

test("requests password reset with neutral message on success and error, and returns to login", async ({
  page,
}) => {
  let failResetRequest = false;
  const auth = await mockNeonAuth(page, {
    authenticated: false,
    onRequestPasswordReset: () =>
      failResetRequest
        ? { status: 400, json: { code: "USER_NOT_FOUND", message: "Not found" } }
        : { status: 200, json: { status: true } },
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();

  await page.getByRole("button", { name: "¿Olvidaste tu contraseña?" }).click();
  await page.getByLabel("Correo electrónico").fill("existente@example.com");
  await page.getByRole("button", { name: "Enviar enlace" }).click();

  const neutralMessage =
    "Si existe una cuenta con ese correo, enviaremos un enlace para definir o restablecer tu contraseña.";
  await expect(page.getByRole("status")).toHaveText(neutralMessage);
  expect(auth.counts.requestPasswordReset).toBe(1);
  expect(auth.getLastRequestPasswordReset()).toEqual({
    email: "existente@example.com",
    redirectTo: "http://127.0.0.1:5174/",
  });

  failResetRequest = true;
  await page.getByLabel("Correo electrónico").fill("desconocido@example.com");
  await page.getByRole("button", { name: "Enviar enlace" }).click();

  await expect(page.getByRole("status")).toHaveText(neutralMessage);
  expect(auth.counts.requestPasswordReset).toBe(2);
  expect(auth.getLastRequestPasswordReset()).toEqual({
    email: "desconocido@example.com",
    redirectTo: "http://127.0.0.1:5174/",
  });

  await page.getByRole("button", { name: "Volver a iniciar sesión" }).click();
  await expect(page.getByLabel("Contraseña")).toBeVisible();
  await expect(page.getByRole("button", { name: "Ingresar" })).toBeVisible();
});

test("keeps session active and shows error when /token returns 500", async ({
  page,
}) => {
  const auth = await mockNeonAuth(page, {
    authenticated: true,
    onToken: () => ({
      status: 500,
      json: { code: "INTERNAL_ERROR", message: "Upstream unavailable" },
    }),
  });

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("alert")).toHaveText(
    "No se pudo conectar con Coral. Revisa tu conexión e intenta de nuevo.",
  );
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toHaveCount(0);
  expect(auth.counts.signOut).toBe(0);
  expect(auth.isAuthenticated()).toBe(true);
});

test("signs out and returns to login when /token returns 401", async ({
  page,
}) => {
  const auth = await mockNeonAuth(page, {
    authenticated: true,
    onToken: () => ({
      status: 401,
      json: { code: "UNAUTHORIZED", message: "Unauthorized" },
    }),
  });

  await page.route("http://127.0.0.1:8000/**", async (route) => {
    return route.fulfill({ json: { items: [] } });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();
  expect(auth.counts.signOut).toBe(1);
  expect(auth.isAuthenticated()).toBe(false);
});
