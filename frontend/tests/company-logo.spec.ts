import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { hasImageSignature, readImageSize } from "../src/image-header";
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
  credit_note_resolution: {
    number: "18760000002",
    prefix: "NC",
    range_from: 1,
    range_to: 500,
    valid_from: "2026-01-01",
    valid_to: "2027-12-31",
  },
  debit_note_resolution: {
    number: "18760000003",
    prefix: "ND",
    range_from: 1,
    range_to: 300,
    valid_from: "2026-01-01",
    valid_to: "2027-12-31",
  },
};
const companyPath = `/companies/${companyId}`;
const logoPath = `${companyPath}/logo`;
const noteResolutions = {
  credit_note_resolution: savedCompany.credit_note_resolution,
  debit_note_resolution: savedCompany.debit_note_resolution,
};
const expectOmitsNoteResolutions = (body: Record<string, unknown>) => {
  for (const field of Object.keys(noteResolutions)) expect(body).not.toHaveProperty(field);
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
      server.company = { ...savedCompany, ...server.company, ...body, id: companyId };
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

async function holdLogoWrites(page: Page, outcome: "fails" | "succeeds") {
  const releases: (() => void)[] = [];
  await page.route(`http://127.0.0.1:8000${logoPath}`, async (route) => {
    if (route.request().method() === "GET" || releases.length > 0) return route.fallback();
    await new Promise<void>((resolve) => releases.push(resolve));
    return outcome === "succeeds"
      ? route.fallback()
      : route.fulfill({
          status: 500,
          json: { code: "internal_error", detail: "Falla tardía ficticia." },
        });
  });
  return {
    waitUntilHeld: () => expect.poll(() => releases.length).toBe(1),
    release: () => releases[0](),
  };
}

const enabledControls = (page: Page) =>
  page.locator("form").locator("input:enabled, select:enabled, button:enabled");

async function reopenCompany(page: Page) {
  await button(page, "Usuarios").click();
  await expect(page.getByRole("heading", { name: "Datos de la empresa." })).toHaveCount(0);
  await button(page, "Empresa").click();
  await expect(page.getByRole("heading", { name: "Datos de la empresa." })).toBeVisible();
}

test("changing only the logo never rewrites the company, even if the upload fails", async ({
  page,
}) => {
  const server = await openForm(page, { editing: true, failures: { PUT: 1 } });
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  await expect(page.getByRole("alert")).toContainText("no pudimos subir el logo");
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  await expectLoaded(currentLogo(page));
  await button(page, "Quitar logo").click();
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  await expect(currentLogo(page)).toHaveCount(0);
  expect(server.writes).toEqual([`PUT ${logoPath}`, `PUT ${logoPath}`, `DELETE ${logoPath}`]);
  expect(server.company).toMatchObject(noteResolutions);
});

test("saving company data with a logo keeps the note resolutions", async ({ page }) => {
  const server = await openForm(page, { editing: true });
  await page.getByRole("textbox", { name: "Razón social" }).fill("Empresa Renombrada SAS");
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.writes).toEqual([`PUT ${companyPath}`, `PUT ${logoPath}`]);
  expect(server.companyBodies[0]).toMatchObject({ legal_name: "Empresa Renombrada SAS" });
  expectOmitsNoteResolutions(server.companyBodies[0]);
  expect(server.company).toMatchObject(noteResolutions);
});

test("removing the previous address keeps the note resolutions", async ({ page }) => {
  const server = await openForm(page, { editing: true, logoUrl: previousUrl });
  await button(page, "Quitar logo").click();
  await button(page, "Guardar cambios").click();
  await expect(page.getByText("Empresa guardada.")).toBeVisible();
  expect(server.companyBodies).toHaveLength(1);
  expect(server.companyBodies[0]).toMatchObject({ logo_url: null });
  expectOmitsNoteResolutions(server.companyBodies[0]);
  expect(server.company).toMatchObject(noteResolutions);
});

const pngWithSize = (width: number, height: number) => {
  const content = Buffer.from(png);
  content.writeUInt32BE(width, 16);
  content.writeUInt32BE(height, 20);
  return content;
};

const jpegSegment = (marker: number, data: Buffer) => {
  const header = Buffer.from([0xff, marker, 0, 0]);
  header.writeUInt16BE(data.length + 2, 2);
  return Buffer.concat([header, data]);
};

const withMetadata = (content: Buffer) =>
  Buffer.concat([
    content.subarray(0, 2),
    jpegSegment(0xe1, Buffer.alloc(65_000, 0xc0)),
    Buffer.from([0xff]),
    jpegSegment(0xfe, Buffer.from([0xff, 0xc0, 0, 1])),
    content.subarray(2),
  ]);

const markersWithoutLength = {
  TEM: 0x01,
  RST0: 0xd0,
  RST7: 0xd7,
  SOI: 0xd8,
};

const jpegWithMisleadingFrame = (marker: number) => {
  const wide = image("logo-ancho-excedido.jpg");
  const skippedByMisreading = 4 + 0xffe2;
  const leading = Buffer.concat([
    wide.subarray(0, 2),
    Buffer.from([0xff, marker]),
    jpegSegment(0xe2, Buffer.alloc(8)),
    wide.subarray(2),
  ]);
  return Buffer.concat([
    leading,
    Buffer.alloc(skippedByMisreading - leading.length),
    jpegSegment(0xc0, Buffer.from([8, 0, 1, 0, 1, 1, 1, 0x11, 0])),
  ]);
};

test("markers without length never hide the real JPEG size", () => {
  const realSize = readImageSize(image("logo-ancho-excedido.jpg"));
  expect(realSize!.width).toBe(4097);
  for (const marker of Object.values(markersWithoutLength))
    expect(readImageSize(jpegWithMisleadingFrame(marker))).toEqual(realSize);
  for (const marker of [0x00, 0xd9, 0xda])
    expect(readImageSize(jpegWithMisleadingFrame(marker))).toBeNull();
});

test("JPEG segments with an impossible length have no readable size", () => {
  const frame = jpeg.subarray(2);
  for (const segment of [
    [0xff, 0xe2, 0, 0],
    [0xff, 0xe2, 0, 1],
    [0xff, 0xe2, 0xff, 0xff],
    [0xff, 0xc0, 0, 6, 8, 0, 1, 0, 1],
  ])
    expect(
      readImageSize(Buffer.concat([jpeg.subarray(0, 2), Buffer.from(segment), frame])),
    ).toBeNull();
  expect(readImageSize(Buffer.from([0xff, 0xd8, 0xff, 0xc0, 0, 20, 8, 0, 1, 0, 1]))).toBeNull();
});

test("the declared size is read from PNG and JPEG headers", () => {
  expect(readImageSize(pngWithSize(4097, 3))).toEqual({ width: 4097, height: 3 });
  expect(readImageSize(pngWithSize(3, 0xffffffff))).toEqual({ width: 3, height: 0xffffffff });
  const wide = image("logo-ancho-excedido.jpg");
  const tall = image("logo-alto-excedido.jpg");
  expect(readImageSize(wide)!.width).toBeGreaterThan(4096);
  expect(readImageSize(tall)!.height).toBeGreaterThan(4096);
  expect(readImageSize(withMetadata(wide))).toEqual(readImageSize(wide));
  expect(readImageSize(image("logo-progresivo.jpg"))).not.toBeNull();
});

test("a header without a readable size is never given dimensions", () => {
  const unreadable = [
    png.subarray(0, 23),
    Buffer.concat([png.subarray(0, 12), Buffer.from("IDAT"), png.subarray(16)]),
    jpeg.subarray(0, 4),
    Buffer.from([0xff, 0xd8, 0xff, 0xff, 0xff]),
    Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0, 0, 0, 0, 0]),
    Buffer.from([0xff, 0xd8, 0xff, 0xda, 0, 2, 0, 0, 0, 0, 0, 0]),
  ];
  for (const content of unreadable) {
    expect(hasImageSignature(content)).toBe(true);
    expect(readImageSize(content)).toBeNull();
  }
  expect(hasImageSignature(Buffer.from("GIF89a"))).toBe(false);
});

for (const [name, file] of [
  ["PNG", { ...pngFile, buffer: pngWithSize(60_000, 60_000) }],
  ["JPEG", { ...jpegFile, buffer: image("logo-alto-excedido.jpg") }],
  [
    "JPEG with a misleading frame after TEM",
    { ...jpegFile, buffer: jpegWithMisleadingFrame(markersWithoutLength.TEM) },
  ],
  ["JPEG with metadata", { ...jpegFile, buffer: withMetadata(image("logo-ancho-excedido.jpg")) }],
] as const) {
  test(`an oversized ${name} is rejected without decoding it`, async ({ page }) => {
    await openForm(page);
    await page.evaluate(() => {
      const decode = window.createImageBitmap.bind(window);
      Object.assign(window, {
        decodedImages: 0,
        createImageBitmap: (source: Blob) => {
          (window as unknown as { decodedImages: number }).decodedImages++;
          return decode(source);
        },
      });
    });
    const decoded = () =>
      page.evaluate(() => (window as unknown as { decodedImages: number }).decodedImages);
    await logoInput(page).setInputFiles(file);
    await expect(page.getByRole("alert")).toContainText("más de 4096 píxeles");
    expect(await decoded()).toBe(0);
    await logoInput(page).setInputFiles(pngFile);
    await expectLoaded(preview(page));
    expect(await decoded()).toBe(1);
  });
}

test("a failure that arrives after reopening the form retries the original file", async ({
  page,
}) => {
  const server = await openForm(page, { editing: true });
  const upload = await holdLogoWrites(page, "fails");
  await logoInput(page).setInputFiles(jpegFile);
  await button(page, "Guardar cambios").click();
  await upload.waitUntilHeld();
  await reopenCompany(page);
  await expect(enabledControls(page)).toHaveCount(0);
  await expect(preview(page)).toHaveCount(0);
  upload.release();
  await expect(page.getByRole("alert")).toContainText("Falla tardía ficticia.");
  await expectLoaded(preview(page));
  expect(server.uploads).toEqual([]);
  await button(page, "Reintentar solo el logo").click();
  await expect(page.getByText("Logo actualizado.")).toBeVisible();
  expect(server.uploads).toMatchObject([{ mime: "image/jpeg" }]);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expectLoaded(currentLogo(page));
});

for (const [name, stored, prepare] of [
  ["uploaded", null, (page: Page) => logoInput(page).setInputFiles(pngFile)],
  [
    "removed",
    { mime: "image/png", content: png },
    (page: Page) => button(page, "Quitar logo").click(),
  ],
] as const) {
  test(`the form cannot be edited while the logo is being ${name}`, async ({ page }) => {
    await openForm(page, { editing: true, stored });
    const write = await holdLogoWrites(page, "succeeds");
    const legalName = page.getByRole("textbox", { name: "Razón social" });
    await legalName.fill("Empresa Renombrada SAS");
    await prepare(page);
    await button(page, "Guardar cambios").click();
    await write.waitUntilHeld();
    await expect(enabledControls(page)).toHaveCount(0);
    await expect(legalName).toBeDisabled();
    await expect(page.getByRole("combobox", { name: "Ambiente" })).toBeDisabled();
    write.release();
    await expect(page.getByText("Empresa guardada.")).toBeVisible();
    await expect(legalName).toBeEnabled();
    await expect(legalName).toHaveValue("Empresa Renombrada SAS");
  });
}

test("the form cannot be edited while the logo is retried", async ({ page }) => {
  await openForm(page, { editing: true, failures: { PUT: 1 } });
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  await expect(page.getByRole("alert")).toContainText("no pudimos subir el logo");
  const write = await holdLogoWrites(page, "succeeds");
  await button(page, "Reintentar solo el logo").click();
  await write.waitUntilHeld();
  await expect(enabledControls(page)).toHaveCount(0);
  write.release();
  await expect(page.getByText("Logo actualizado.")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Razón social" })).toBeEnabled();
});

for (const [name, method, prepare, expectSettled] of [
  [
    "upload",
    "PUT",
    (page: Page) => logoInput(page).setInputFiles(jpegFile),
    async (page: Page) => {
      await expectLoaded(currentLogo(page));
      await expect
        .poll(() =>
          currentLogo(page).evaluate(async (element: HTMLImageElement) => {
            const response = await fetch(element.src);
            return (await response.blob()).type;
          }),
        )
        .toBe("image/jpeg");
    },
  ],
  [
    "removal",
    "DELETE",
    (page: Page) => button(page, "Quitar logo").click(),
    async (page: Page) => {
      await expect(page.getByText("Elegir imagen", { exact: true })).toBeVisible();
      await expect(currentLogo(page)).toHaveCount(0);
    },
  ],
] as const) {
  test(`reopening the form during a logo ${name} waits for it and shows its result`, async ({
    page,
  }) => {
    const server = await openForm(page, {
      editing: true,
      stored: { mime: "image/png", content: png },
    });
    const write = await holdLogoWrites(page, "succeeds");
    await expectLoaded(currentLogo(page));
    await prepare(page);
    await button(page, "Guardar cambios").click();
    await write.waitUntilHeld();
    for (let visit = 0; visit < 2; visit++) {
      await reopenCompany(page);
      await expectLoaded(currentLogo(page));
      await expect(button(page, "Guardando…")).toBeDisabled();
      await expect(enabledControls(page)).toHaveCount(0);
    }
    expect(server.writes).toEqual([]);
    write.release();
    await expect(button(page, "Guardar cambios")).toBeEnabled();
    await expectSettled(page);
    await expect(page.getByRole("alert")).toHaveCount(0);
    expect(server.writes).toEqual([`${method} ${logoPath}`]);
  });
}

test("reopening the form during a logo retry cannot start a second retry", async ({ page }) => {
  const server = await openForm(page, { editing: true, failures: { PUT: 1 } });
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  const retry = button(page, "Reintentar solo el logo");
  await expect(retry).toBeEnabled();
  const write = await holdLogoWrites(page, "succeeds");
  await retry.click();
  await write.waitUntilHeld();
  await reopenCompany(page);
  await expect(retry).toBeDisabled();
  await expect(enabledControls(page)).toHaveCount(0);
  write.release();
  await expectLoaded(currentLogo(page));
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(button(page, "Guardar cambios")).toBeEnabled();
  expect(server.writes).toEqual([`PUT ${logoPath}`, `PUT ${logoPath}`]);
});

test("reopening the form while the company is saved with a logo reloads its data", async ({
  page,
}) => {
  const server = await openForm(page, { editing: true });
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  let held = false;
  await page.route(`http://127.0.0.1:8000${companyPath}`, async (route) => {
    if (route.request().method() === "PUT") {
      held = true;
      await released;
    }
    return route.fallback();
  });
  const legalName = page.getByRole("textbox", { name: "Razón social" });
  await legalName.fill("Empresa Renombrada SAS");
  await logoInput(page).setInputFiles(pngFile);
  await button(page, "Guardar cambios").click();
  await expect.poll(() => held).toBe(true);
  await reopenCompany(page);
  await expect(legalName).toHaveValue("Empresa Ficticia SAS");
  await expect(enabledControls(page)).toHaveCount(0);
  release();
  await expect(legalName).toHaveValue("Empresa Renombrada SAS");
  await expect(legalName).toBeEnabled();
  await expectLoaded(currentLogo(page));
  expect(server.writes).toEqual([`PUT ${companyPath}`, `PUT ${logoPath}`]);
});
