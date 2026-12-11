import { expect, test } from "@playwright/test";

test("invitation link asks for a password before opening the app", async ({
  page,
}) => {
  const user = {
    id: "user-test",
    aud: "authenticated",
    email: "test@example.com",
    app_metadata: {},
    user_metadata: {},
    created_at: "2026-01-01T00:00:00Z",
  };
  await page.addInitScript(
    (u) =>
      localStorage.setItem(
        "sb-coral-ui-test-auth-token",
        JSON.stringify({
          access_token: "test-token",
          refresh_token: "test-refresh",
          expires_at: Math.floor(Date.now() / 1000) + 3600,
          expires_in: 3600,
          token_type: "bearer",
          user: u,
        }),
      ),
    user,
  );
  let savedPassword: string | undefined;
  await page.route("https://coral-ui-test.supabase.co/**", (route) => {
    const request = route.request();
    if (
      new URL(request.url()).pathname === "/auth/v1/user" &&
      request.method() === "PUT"
    ) {
      savedPassword = request.postDataJSON().password;
      return route.fulfill({ json: user });
    }
    return route.fulfill({ json: {} });
  });
  await page.route("http://127.0.0.1:8000/**", (route) =>
    new URL(route.request().url()).pathname === "/me"
      ? route.fulfill({
          json: {
            user_id: "user-test",
            email: "test@example.com",
            companies: [],
          },
        })
      : route.fulfill({ json: [] }),
  );
  await page.goto("/#type=invite");
  await expect(
    page.getByRole("heading", { name: "Crea tu contraseña" }),
  ).toBeVisible();
  await page.getByLabel("Nueva contraseña").fill("clave-segura-1");
  await page.getByLabel("Confirma la contraseña").fill("otra-clave-12");
  await page.getByRole("button", { name: "Guardar y entrar" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "Las contraseñas no coinciden.",
  );
  expect(savedPassword).toBeUndefined();
  await page.getByLabel("Confirma la contraseña").fill("clave-segura-1");
  await page.getByRole("button", { name: "Guardar y entrar" }).click();
  await expect(
    page.getByRole("heading", { name: "Crea tu contraseña" }),
  ).toBeHidden();
  expect(savedPassword).toBe("clave-segura-1");
});
