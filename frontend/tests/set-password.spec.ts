import { expect, test } from "@playwright/test";
import { mockNeonAuth } from "./auth-mock";

test("password reset link asks for a password without an active session and returns to login", async ({
  page,
}) => {
  const auth = await mockNeonAuth(page, {
    authenticated: false,
  });

  await page.goto("/?token=reset-token-123");
  await expect(
    page.getByRole("heading", { name: "Crea tu contraseña" }),
  ).toBeVisible();

  await page.getByLabel("Nueva contraseña").fill("clave-segura-1");
  await page.getByLabel("Confirma la contraseña").fill("otra-clave-12");
  await page.getByRole("button", { name: "Guardar y entrar" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "Las contraseñas no coinciden.",
  );
  expect(auth.getLastResetPassword()).toBeNull();

  await page.getByLabel("Confirma la contraseña").fill("clave-segura-1");
  await page.getByRole("button", { name: "Guardar y entrar" }).click();

  await expect(
    page.getByRole("heading", { name: "Entra a Coral" }),
  ).toBeVisible();
  expect(auth.getLastResetPassword()).toEqual({
    newPassword: "clave-segura-1",
    token: "reset-token-123",
  });
  expect(new URL(page.url()).searchParams.has("token")).toBe(false);
});

test("password reset shows a clear error when the token is rejected", async ({
  page,
}) => {
  await mockNeonAuth(page, {
    authenticated: false,
    onResetPassword: () => ({
      status: 400,
      json: { code: "INVALID_TOKEN", message: "Invalid token" },
    }),
  });

  await page.goto("/?token=expired-token");
  await page.getByLabel("Nueva contraseña").fill("clave-segura-1");
  await page.getByLabel("Confirma la contraseña").fill("clave-segura-1");
  await page.getByRole("button", { name: "Guardar y entrar" }).click();

  await expect(page.getByRole("alert")).toHaveText(
    "No pudimos guardar la contraseña. Pide un nuevo enlace de recuperación.",
  );
});

test("back to login button clears reset token from URL and returns to login", async ({
  page,
}) => {
  await mockNeonAuth(page, { authenticated: false });

  await page.goto("/?token=reset-token-123");
  await expect(
    page.getByRole("heading", { name: "Crea tu contraseña" }),
  ).toBeVisible();

  await page.getByRole("button", { name: "Volver a iniciar sesión" }).click();

  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();
  expect(new URL(page.url()).searchParams.has("token")).toBe(false);
});

test("invalid token error query shows message without form and back button clears URL", async ({
  page,
}) => {
  await mockNeonAuth(page, { authenticated: false });

  await page.goto("/?error=INVALID_TOKEN");
  await expect(
    page.getByRole("heading", { name: "Crea tu contraseña" }),
  ).toBeVisible();
  await expect(page.getByRole("alert")).toHaveText(
    "El enlace de recuperación no es válido o venció. Solicita uno nuevo desde el inicio de sesión.",
  );
  await expect(page.getByLabel("Nueva contraseña")).toHaveCount(0);

  await page.getByRole("button", { name: "Volver a iniciar sesión" }).click();

  await expect(page.getByRole("heading", { name: "Entra a Coral" })).toBeVisible();
  expect(new URL(page.url()).searchParams.has("error")).toBe(false);
});
