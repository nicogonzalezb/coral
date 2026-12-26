import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "./tests",
  use: { baseURL: "http://127.0.0.1:5174", headless: true },
  webServer: {
    command: "npm run dev -- --port 5174 --strictPort",
    url: "http://127.0.0.1:5174",
    reuseExistingServer: false,
    env: {
      CHOKIDAR_USEPOLLING: "1",
      VITE_NEON_AUTH_URL:
        "https://coral-ui-test.neonauth.example.aws.neon.tech/neondb/auth",
      VITE_API_URL: "http://127.0.0.1:8000",
    },
  },
});
