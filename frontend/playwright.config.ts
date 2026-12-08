// Smoke the fixture build in the installed Edge using the desktop CSP.
import { defineConfig } from "@playwright/test";

const swiftshader = process.env.E2E_SWIFTSHADER === "1";
const gifBenchmark = process.env.SHARPPY_GIF_BENCHMARK_OUT !== undefined;
const benchmarkChromium = gifBenchmark ? process.env.SHARPPY_GIF_BENCHMARK_CHROMIUM : undefined;

export default defineConfig({
  testDir: "e2e",
  testIgnore: gifBenchmark ? [] : ["**/e2e/forecast-export-benchmark.spec.ts"],
  outputDir: "test-results",
  workers: 1,
  retries: 0,
  reporter: [["list"]],
  timeout: 60_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: "http://127.0.0.1:4173",
    ...(benchmarkChromium === undefined ? { channel: "msedge" } : {}),
    headless: true,
    // Keep DOM/network diagnostics without continuous GPU readbacks during map animation.
    trace: gifBenchmark ? "off" : { mode: "retain-on-failure", screenshots: false },
    screenshot: "only-on-failure",
    viewport: { width: 1440, height: 900 },
    launchOptions: { args: swiftshader ? ["--enable-unsafe-swiftshader"] : [],
      ...(benchmarkChromium === undefined ? {} : { executablePath: benchmarkChromium }) },
  },
  webServer: {
    command: "npm run preview:fixture",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
