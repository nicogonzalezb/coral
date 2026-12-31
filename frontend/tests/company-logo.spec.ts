import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { mockNeonAuth } from "./auth-mock";

const userId = "11111111-1111-4111-8111-111111111111";
const companyId = "33333333-3333-4333-8333-333333333333";
const previousUrl = "https://logos.ejemplo.test/anterior.png";
const maxLogoBytes = 1024 * 1024;

const image = (name: string) =>
  readFileSync(new URL(`../../backend/tests/imagenes/${name}`, import.meta.url));
const png = image("logo.png");
const jpeg = image("logo.jpg");
const pngFile = { name: "logo.png", mimeType: "image/png", buffer: png };
const jpegFile = { name: "logo.jpg", mimeType: "image/jpeg", buffer: jpeg };

const savedCompany = {
  id: companyId,
  nit: "900123456",
  dv: "8",
  legal_name: "Empresa Ficticia SAS",
  environment: "sandbox",
  regime: null,
  logo_url: null as string | null,
  contact_email: null,
  contact_phone: null,
  contact_address: null,
  maticerts_account_id: null,
  resolution: null,
};

interface StoredImage {
  mime: string;
  content: Buffer;
}

interface Scenario {
  editing?: boolean;
  logoUrl?: string | null;
  stored?: StoredImage | null;
  failures?: Partial<Record<"GET" | "PUT" | "DELETE", number>>;
}

async function openForm(
  page: Page,
  { editing = false, logoUrl = null, stored = null, failures = {} }: Scenario = {},
) {
  const server = {
    company: editing ? { ...savedCompany, logo_url: logoUrl } : null,
    stored,
    failures,
    writes: [] as string[],
    companyBodies: [] as Record<string, unknown>[],
    uploads: [] as { mime: string; authorization: string }[],
  };
  await page.addInitScript(() => {
    const live = new Set<string>();
    const create = URL.createObjectURL.bind(URL);
    const revoke = URL.revokeObjectURL.bind(URL);
    URL.createObjectURL = (source: Blob | MediaSource) => {
      const url = create(source);
      live.add(url);
      return url;
    };
    URL.revokeObjectURL = (url: string) => {
      live.delete(url);
      revoke(url);
    };
    Object.assign(window, { liveObjectUrls: live });
  });
  await mockNeonAuth(page, { authenticated: true, userId });
  await page.route(previousUrl, (route) =>
    route.fulfill({ contentType: "image/png", body: png }),
  );
  await page.route("http://127.0.0.1:8000/**", async (route) => {
    const request = route.request();
    const method = request.method();
    const path = new URL(request.url()).pathname;
    if (method !== "GET") server.writes.push(`${method} ${path}`);
    if (path === `/companies/${companyId}/logo`) {
      const kind = method as "GET" | "PUT" | "DELETE";
      if (server.failures[kind]) {
        server.failures[kind]!--;
        return route.fulfill({
          status: 500,
          json: { code: "internal_error", detail: "Falla ficticia del servidor." },
        });
      }
      const headers = await request.allHeaders();
      if (method === "PUT") {
        const mime = headers["content-type"];
        server.uploads.push({ mime, authorization: headers.authorization });
        server.stored = { mime, content: mime === "image/png" ? png : jpeg };
        return route.fulfill({ json: { mime_type: mime, size_bytes: 1, updated_at: "" } });
      }
      if (method === "DELETE") {
        server.stored = null;
        return route.fulfill({ status: 204 });
      }
      expect(headers.authorization).toMatch(/^Bearer .+/);
      return server.stored
        ? route.fulfill({ contentType: server.stored.mime, body: server.stored.content })
        : route.fulfill({
            status: 404,
            json: { code: "logo_not_found", detail: "La empresa no tiene un logo subido." },
          });
    }
    if (path === "/me")
      return route.fulfill({
        json: {
          user_id: userId,
          email: "test@example.com",
          companies: server.company
            ? [{ ...savedCompany, role: "admin", can_issue: false, issue_block_reason: null }]
            : [],
        },
      });
    if (path === "/setup") return route.fulfill({ json: { can_create_company: true } });
    if (path === "/companies" || path === `/companies/${companyId}`) {
      if (method === "GET") return route.fulfill({ json: server.company });
      const body = request.postDataJSON();
      server.companyBodies.push(body);
      server.company = { ...body, id: companyId };
      return route.fulfill({ status: method === "POST" ? 201 : 200, json: server.company });
    }
    return route.fulfill({ json: { items: [] } });
  });
  await page.goto("/");
  if (editing) await page.getByRole("button", { name: "Empresa", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: editing ? "Datos de la empresa." : "Crea tu empresa." }),
  ).toBeVisible();
  return server;
}

const logoInput = (page: Page) => page.getByLabel("Logo de la empresa (opcional)");
const preview = (page: Page) => page.getByRole("img", { name: "Vista previa del logo" });
const currentLogo = (page: Page) => page.getByRole("img", { name: "Logo actual de la empresa" });
const previousLogo = (page: Page) =>
  page.getByRole("img", { name: "Logo anterior de la empresa" });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

const liveUrls = (page: Page) =>
  page.evaluate(
    () => (window as unknown as { liveObjectUrls: Set<string> }).liveObjectUrls.size,
  );

const expectLoaded = async (locator: ReturnType<typeof preview>) => {
  await expect(locator).toBeVisible();
  await expect
    .poll(() => locator.evaluate((element: HTMLImageElement) => element.naturalWidth))
    .toBeGreaterThan(0);
};

const fillRequired = async (page: Page) => {
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Ficticia SAS");
  await page.getByRole("textbox", { name: "NIT sin dígito de verificación" }).fill("900123456");
  await page.getByRole("textbox", { name: "DV" }).fill("8");
};

test("the form offers a file selector with visible limits and no address field", async ({
  page,
}) => {
  await openForm(page);
  await expect(page.getByText("Dirección del logo")).toHaveCount(0);
  await expect(page.locator('input[type="url"]')).toHaveCount(0);
  await expect(logoInput(page)).toHaveAttribute("type", "file");
  await expect(logoInput(page)).toHaveAttribute("accept", "image/png,image/jpeg");
  await expect(logoInput(page)).toHaveAccessibleDescription(
    "Imagen PNG o JPEG, de hasta 1 MiB y 4096 píxeles por lado.",
  );
  const chooser = page.waitForEvent("filechooser");
  await page.getByText("Elegir imagen", { exact: true }).click();
  await (await chooser).setFiles(pngFile);
  await expectLoaded(preview(page));
  await page.setViewportSize({ width: 375, height: 812 });
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
  ).toBe(true);
});

test("the preview can be replaced and discarded, releasing temporary addresses", async ({
  page,
}) => {
  const server = await openForm(page);
  await logoInput(page).setInputFiles(pngFile);
  await expectLoaded(preview(page));
  const firstSource = await preview(page).getAttribute("src");
  await logoInput(page).setInputFiles(jpegFile);
  await expect(page.getByText("logo.jpg")).toBeVisible();
  await expect(preview(page)).not.toHaveAttribute("src", firstSource!);
  await expectLoaded(preview(page));
  expect(await liveUrls(page)).toBe(1);
  await button(page, "Descartar imagen elegida").click();
  await expect(preview(page)).toHaveCount(0);
  await expect(logoInput(page)).toBeFocused();
  expect(await liveUrls(page)).toBe(0);
  expect(server.writes).toEqual([]);
});

for (const [name, file, message] of [
  [
    "an SVG",
    { name: "logo.svg", mimeType: "image/svg+xml", buffer: Buffer.from("<svg/>") },
    /no es una imagen PNG o JPEG/,
  ],
  [
    "a GIF renamed as PNG",
    { name: "logo.png", mimeType: "image/png", buffer: Buffer.from("GIF89a-ficticio") },
    /no es una imagen PNG o JPEG/,
  ],
  [
    "a file one byte over the limit",
    {
      name: "logo.png",
      mimeType: "image/png",
      buffer: Buffer.concat([png, Buffer.alloc(maxLogoBytes + 1 - png.length)]),
    },
    /pesa más de 1 MiB/,
  ],
  [
    "an empty file",
    { name: "logo.png", mimeType: "image/png", buffer: Buffer.alloc(0) },
    /está vacío/,
  ],
  [
    "a damaged image",
    { name: "logo.png", mimeType: "image/png", buffer: png.subarray(0, 20) },
    /No pudimos abrir la imagen/,
  ],
  [
    "an image that is too wide",
    { name: "logo.jpg", mimeType: "image/jpeg", buffer: image("logo-ancho-excedido.jpg") },
    /más de 4096 píxeles/,
  ],
] as const) {
  test(`${name} is rejected before any request`, async ({ page }) => {
    const server = await openForm(page);
    await page.waitForLoadState("networkidle");
    let requests = 0;
    page.on("request", (request) => {
      if (request.url().startsWith("http://127.0.0.1:8000")) requests++;
    });
    await logoInput(page).setInputFiles(file);
    await expect(page.getByRole("alert")).toHaveText(message);
    await expect(preview(page)).toHaveCount(0);
    expect(requests).toBe(0);
    await logoInput(page).setInputFiles(pngFile);
    await expectLoaded(preview(page));
    await expect(page.getByRole("alert")).toHaveCount(0);
    expect(server.writes).toEqual([]);
  });
}

test("a rejected file keeps the image chosen before", async ({ page }) => {
  await openForm(page);
  await logoInput(page).setInputFiles(pngFile);
  await expectLoaded(preview(page));
  await logoInput(page).setInputFiles({
    name: "logo.gif",
    mimeType: "image/gif",
    buffer: Buffer.from("GIF89a"),
  });
  await expect(page.getByRole("alert")).toContainText("no es una imagen PNG o JPEG");
  await expectLoaded(preview(page));
});

test("creating saves the company first and then uploads the file", async ({ page }) => {
  const server = await openForm(page);
  await fillRequired(page);
  await logoInput(page).setInputFiles(jpegFile);
  await expectLoaded(preview(page));
  await button(page, "Crear empresa").click();
  await expect(page.getByRole("heading", { name: "Facturas de venta." })).toBeVisible();
  expect(server.writes).toEqual(["POST /companies", `PUT /companies/${companyId}/logo`]);
  expect(server.companyBodies[0]).toMatchObject({ logo_url: null });
  expect(server.uploads).toEqual([
    { mime: "image/jpeg", authorization: expect.stringMatching(/^Bearer .+/) },
  ]);
  await expect.poll(() => liveUrls(page)).toBe(0);
});

test("the uploaded body is the chosen file without wrapping", async ({ page }) => {
  await openForm(page, { editing: true });
  await page.evaluate(() => {
    const original = window.fetch;
    window.fetch = async (input, init) => {
      if (init?.method === "PUT" && String(input).endsWith("/logo"))
        Object.assign(window, {
          sentLogo: Array.from(new Uint8Array(await new Response(init.body).arrayBuffer())),
        });
      return original(input, init);
    };
  });
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  const sent = await page.evaluate(
    () => (window as unknown as { sentLogo: number[] }).sentLogo,
  );
  expect(Buffer.from(sent).equals(png)).toBe(true);
});

test("a failed upload opens the created company and retries only the image", async ({ page }) => {
  const server = await openForm(page, { failures: { PUT: 2 } });
  await fillRequired(page);
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Crear empresa").click();
  await expect(page.getByRole("heading", { name: "Datos de la empresa." })).toBeVisible();
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("Los datos de la empresa quedaron guardados");
  await expect(alert).toContainText("Falla ficticia del servidor.");
  await expectLoaded(preview(page));
  await button(page, "Reintentar solo el logo").click();
  await expect.poll(() => server.writes.length).toBe(3);
  await expect(alert).toContainText("no pudimos subir el logo");
  await button(page, "Reintentar solo el logo").click();
  await expect(page.getByText("Logo actualizado.")).toBeVisible();
  await expect(alert).toHaveCount(0);
  await expectLoaded(currentLogo(page));
  const upload = `PUT /companies/${companyId}/logo`;
  expect(server.writes).toEqual(["POST /companies", upload, upload, upload]);
  await button(page, "Usuarios").click();
  await expect.poll(() => liveUrls(page)).toBe(0);
  await button(page, "Empresa").click();
  await expectLoaded(currentLogo(page));
  await expect(alert).toHaveCount(0);
});

test("saving other data keeps the uploaded logo and the previous address", async ({ page }) => {
  const server = await openForm(page, {
    editing: true,
    logoUrl: previousUrl,
    stored: { mime: "image/png", content: png },
  });
  await expectLoaded(currentLogo(page));
  await expect(previousLogo(page)).toHaveCount(0);
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Renombrada SAS");
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.writes).toEqual([`PUT /companies/${companyId}`]);
  expect(server.companyBodies[0]).toMatchObject({
    legal_name: "Empresa Renombrada SAS",
    logo_url: previousUrl,
  });
  await expectLoaded(currentLogo(page));
});

test("an uploaded logo is replaced only after saving", async ({ page }) => {
  const server = await openForm(page, {
    editing: true,
    stored: { mime: "image/png", content: png },
  });
  await expectLoaded(currentLogo(page));
  await logoInput(page).setInputFiles(jpegFile);
  await expectLoaded(preview(page));
  await expect(currentLogo(page)).toHaveCount(0);
  expect(server.writes).toEqual([]);
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  await expectLoaded(currentLogo(page));
  expect(server.stored?.mime).toBe("image/jpeg");
  expect(await liveUrls(page)).toBe(1);
});

test("an uploaded logo can be kept or removed, including the previous address", async ({
  page,
}) => {
  const server = await openForm(page, {
    editing: true,
    logoUrl: previousUrl,
    stored: { mime: "image/png", content: png },
    failures: { DELETE: 1 },
  });
  await button(page, "Quitar logo").click();
  await expect(currentLogo(page)).toHaveCount(0);
  await expect(page.getByText("El logo se quitará cuando guardes.")).toBeVisible();
  await button(page, "Conservar logo").click();
  await expectLoaded(currentLogo(page));
  await button(page, "Quitar logo").click();
  expect(server.writes).toEqual([]);
  await button(page, "Guardar cambios").click();
  await expect(page.getByRole("alert")).toContainText("no pudimos quitar el logo");
  await button(page, "Reintentar quitar el logo").click();
  await expect(page.getByText("Logo actualizado.")).toBeVisible();
  const removal = `DELETE /companies/${companyId}/logo`;
  expect(server.writes).toEqual([`PUT /companies/${companyId}`, removal, removal]);
  expect(server.companyBodies[0]).toMatchObject({ logo_url: null });
  await expect(page.locator(".logo-preview")).toHaveCount(0);
  expect(await liveUrls(page)).toBe(0);
});

test("a previous address is shown, kept on save and removable", async ({ page }) => {
  const server = await openForm(page, { editing: true, logoUrl: previousUrl });
  await expectLoaded(previousLogo(page));
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.companyBodies[0]).toMatchObject({ logo_url: previousUrl });
  await button(page, "Quitar logo").click();
  await expect(previousLogo(page)).toHaveCount(0);
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.companyBodies[1]).toMatchObject({ logo_url: null });
  await expect(previousLogo(page)).toHaveCount(0);
  await expect(button(page, "Quitar logo")).toHaveCount(0);
  const update = `PUT /companies/${companyId}`;
  expect(server.writes).toEqual([update, update]);
});

test("a previous address that cannot be shown is still kept", async ({ page }) => {
  const brokenUrl = "https://logos.ejemplo.test/roto.png";
  await page.route(brokenUrl, (route) => route.abort());
  const server = await openForm(page, { editing: true, logoUrl: brokenUrl });
  await expect(page.getByText(/no pudimos mostrarlo. Se conserva/)).toBeVisible();
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.companyBodies[0]).toMatchObject({ logo_url: brokenUrl });
});

test("a failed logo query does not block the form and can be repeated", async ({ page }) => {
  await openForm(page, {
    editing: true,
    logoUrl: previousUrl,
    stored: { mime: "image/png", content: png },
    failures: { GET: 2 },
  });
  await expect(page.getByText(/No pudimos mostrar el logo guardado/)).toBeVisible();
  await expect(previousLogo(page)).toHaveCount(0);
  await expect(button(page, "Guardar cambios")).toBeEnabled();
  await button(page, "Volver a cargar el logo").click();
  await expectLoaded(currentLogo(page));
});
