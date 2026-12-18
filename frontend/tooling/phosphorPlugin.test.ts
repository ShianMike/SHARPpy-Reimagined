import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { buildPhosphorExportMap, rewritePhosphorImports } from "./phosphorPlugin";

const frontendRoot = resolve(import.meta.dirname, "..");
const indexPath = resolve(frontendRoot, "node_modules", "@phosphor-icons", "react", "dist", "index.es.js");
const exportMap = buildPhosphorExportMap(readFileSync(indexPath, "utf8"));

describe("phosphorPlugin", () => {
  it("resolves standard icons, aliases, renamed icons, and IconContext to real dist modules", () => {
    const source = [
      'import { ActivityIcon, CaretDownIcon as ChevronIcon, IconContext, XIcon } from "@phosphor-icons/react";',
      "export const example = [ActivityIcon, ChevronIcon, IconContext, XIcon];",
    ].join("\n");
    const rewritten = rewritePhosphorImports(source, exportMap);
    expect(rewritten).not.toBeNull();
    expect(rewritten).toContain('import { PulseIcon as ActivityIcon } from "@phosphor-icons/react/dist/csr/Pulse";');
    expect(rewritten).toContain('import { CaretDownIcon as ChevronIcon } from "@phosphor-icons/react/dist/csr/CaretDown";');
    expect(rewritten).toContain('import { IconContext } from "@phosphor-icons/react/dist/lib/context";');
    expect(rewritten).toContain('import { XIcon } from "@phosphor-icons/react/dist/csr/X";');
    for (const match of (rewritten ?? "").matchAll(/from "@phosphor-icons\/react\/dist\/([^"]+)"/g)) {
      const target = resolve(frontendRoot, "node_modules", "@phosphor-icons", "react", "dist", `${match[1] ?? ""}.es.js`);
      expect(existsSync(target)).toBe(true);
    }
  });

  it("leaves type specifiers and unknown names untouched", () => {
    const withType = 'import { type Icon, XIcon } from "@phosphor-icons/react";';
    expect(rewritePhosphorImports(withType, exportMap)).toBeNull();

    const withUnknown = 'import { NotARealIconName } from "@phosphor-icons/react";';
    expect(rewritePhosphorImports(withUnknown, exportMap)).toBeNull();
  });
});
