// Fail on uncaught errors and CSP violations during the browser smoke.
import { test as base, expect } from "@playwright/test";

interface Fixtures {
  checkPageErrors: undefined;
}

declare global {
  interface Window {
    __e2eCspViolations?: string[];
  }
}

export const test = base.extend<Fixtures>({
  checkPageErrors: [
    async ({ page }, use) => {
      await page.emulateMedia({ colorScheme: "dark" });
      const errors: string[] = [];
      const pageErrors: string[] = [];
      await page.addInitScript(() => {
        window.__e2eCspViolations = [];
        document.addEventListener("securitypolicyviolation", (event) => {
          window.__e2eCspViolations?.push(`${event.violatedDirective} blocked ${event.blockedURI}`);
        });
      });
      page.on("console", (message) => {
        if (message.type() === "error") errors.push(message.text());
      });
      page.on("pageerror", (error) => {
        pageErrors.push(error.message);
      });

      await use(undefined);

      const violations = await page
        .evaluate(() => window.__e2eCspViolations ?? [])
        .catch(() => [] as string[]);
      expect(pageErrors, "uncaught page errors").toEqual([]);
      expect(errors, "console.error messages").toEqual([]);
      expect(violations, "CSP violations").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };
