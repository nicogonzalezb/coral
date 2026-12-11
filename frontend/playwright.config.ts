import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "./tests",
  use: { baseURL: "http://127.0.0.1:5174", headless: true },
  webServer: {
    command: "npm run dev -- --port 5174 --strictPort",
    url: "http://127.0.0.1:5174",
    reuseExistingServer: false,
    env: {
      VITE_SUPABASE_URL: "https://coral-ui-test.supabase.co",
      VITE_SUPABASE_ANON_KEY: "public-ui-test-key",
      VITE_API_URL: "http://127.0.0.1:8000",
    },
  },
});
