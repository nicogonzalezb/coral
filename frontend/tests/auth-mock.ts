import type { Page, Request } from "@playwright/test";

export const NEON_AUTH_PATTERN =
  "https://coral-ui-test.neonauth.example.aws.neon.tech/**";

export interface MockNeonAuthOptions {
  authenticated?: boolean;
  userId?: string;
  email?: string;
  sessionToken?: string;
  jwt?: string | (() => string | null);
  validPassword?: string;
  onToken?: () => { status?: number; json: unknown };
  onResetPassword?: (body: { newPassword: string; token: string }) => {
    status?: number;
    json: unknown;
  };
  onRequestPasswordReset?: (body: { email: string; redirectTo?: string }) => {
    status?: number;
    json: unknown;
  };
}

function corsHeaders(request: Request): Record<string, string> {
  const origin = request.headers()["origin"] || "http://127.0.0.1:5174";
  const requestedHeaders =
    request.headers()["access-control-request-headers"] ||
    "content-type, authorization, x-neon-client-info";
  return {
    "access-control-allow-origin": origin,
    "access-control-allow-credentials": "true",
    "access-control-allow-methods": "GET, POST, PUT, PATCH, DELETE, OPTIONS",
    "access-control-allow-headers": requestedHeaders,
  };
}

export async function mockNeonAuth(
  page: Page,
  options: MockNeonAuthOptions = {},
) {
  let authenticated = options.authenticated ?? true;
  const userId = options.userId ?? "user-test";
  const email = options.email ?? "test@example.com";
  const sessionToken =
    options.sessionToken ?? "opaque-session-token-32chars-0001";
  const validPassword = options.validPassword ?? "clave-segura-1";
  const resolveJwt = () =>
    typeof options.jwt === "function"
      ? options.jwt()
      : (options.jwt ?? "test-token");

  const counts = {
    getSession: 0,
    token: 0,
    signIn: 0,
    signOut: 0,
    resetPassword: 0,
    requestPasswordReset: 0,
  };

  let lastResetPassword: { newPassword: string; token: string } | null = null;
  let lastRequestPasswordReset: { email: string; redirectTo?: string } | null =
    null;

  const user = {
    id: userId,
    email,
    name: "Usuario de prueba",
    emailVerified: true,
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
  };

  const session = {
    id: "session-test",
    userId,
    token: sessionToken,
    expiresAt: "2099-01-01T00:00:00.000Z",
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
  };

  await page.route(NEON_AUTH_PATTERN, async (route) => {
    const request = route.request();
    const headers = corsHeaders(request);

    if (request.method() === "OPTIONS") {
      return route.fulfill({ status: 204, headers });
    }

    const pathname = new URL(request.url()).pathname;

    if (pathname.endsWith("/get-session") && request.method() === "GET") {
      counts.getSession++;
      if (!authenticated) {
        return route.fulfill({
          status: 200,
          headers: { ...headers, "content-type": "application/json" },
          body: "null",
        });
      }
      return route.fulfill({
        status: 200,
        headers,
        json: { user, session },
      });
    }

    if (pathname.endsWith("/token") && request.method() === "GET") {
      counts.token++;
      if (options.onToken) {
        const result = options.onToken();
        return route.fulfill({
          status: result.status ?? 200,
          headers,
          json: result.json,
        });
      }
      const jwt = authenticated ? resolveJwt() : null;
      if (!jwt) {
        return route.fulfill({
          status: 401,
          headers,
          json: { code: "UNAUTHORIZED", message: "Unauthorized" },
        });
      }
      return route.fulfill({
        status: 200,
        headers,
        json: { token: jwt },
      });
    }

    if (pathname.endsWith("/sign-in/email") && request.method() === "POST") {
      counts.signIn++;
      const body = request.postDataJSON() as {
        email?: string;
        password?: string;
      };
      if (body.email === email && body.password === validPassword) {
        authenticated = true;
        return route.fulfill({
          status: 200,
          headers,
          json: { token: sessionToken, user },
        });
      }
      return route.fulfill({
        status: 401,
        headers,
        json: {
          code: "INVALID_EMAIL_OR_PASSWORD",
          message: "Invalid email or password",
        },
      });
    }

    if (pathname.endsWith("/sign-out") && request.method() === "POST") {
      counts.signOut++;
      authenticated = false;
      return route.fulfill({
        status: 200,
        headers,
        json: { success: true },
      });
    }

    if (pathname.endsWith("/reset-password") && request.method() === "POST") {
      counts.resetPassword++;
      const body = request.postDataJSON() as {
        newPassword: string;
        token: string;
      };
      lastResetPassword = body;
      if (options.onResetPassword) {
        const result = options.onResetPassword(body);
        return route.fulfill({
          status: result.status ?? 200,
          headers,
          json: result.json,
        });
      }
      return route.fulfill({
        status: 200,
        headers,
        json: { status: true },
      });
    }

    if (
      pathname.endsWith("/request-password-reset") &&
      request.method() === "POST"
    ) {
      counts.requestPasswordReset++;
      const body = request.postDataJSON() as {
        email: string;
        redirectTo?: string;
      };
      lastRequestPasswordReset = body;
      if (options.onRequestPasswordReset) {
        const result = options.onRequestPasswordReset(body);
        return route.fulfill({
          status: result.status ?? 200,
          headers,
          json: result.json,
        });
      }
      return route.fulfill({
        status: 200,
        headers,
        json: { status: true },
      });
    }

    return route.fulfill({ status: 200, headers, json: {} });
  });

  return {
    counts,
    isAuthenticated: () => authenticated,
    setAuthenticated: (value: boolean) => {
      authenticated = value;
    },
    getLastResetPassword: () => lastResetPassword,
    getLastRequestPasswordReset: () => lastRequestPasswordReset,
  };
}
