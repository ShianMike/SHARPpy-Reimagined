import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { Plugin } from "vite";

export interface PhosphorBinding {
  subpath: string;
  imported: string;
}

const IMPORT_STATEMENT = /import\s*\{([^}]+)\}\s*from\s*["']@phosphor-icons\/react["']\s*;?/g;

export function buildPhosphorExportMap(indexSource: string): Map<string, PhosphorBinding> {
  const locals = new Map<string, PhosphorBinding>();
  for (const match of indexSource.matchAll(/import\s*\{([^}]+)\}\s*from\s*"\.\/([^"]+)";/g)) {
    const subpath = match[2];
    if (subpath === undefined) continue;
    for (const part of (match[1] ?? "").split(",")) {
      const piece = part.trim();
      if (piece === "") continue;
      const exportSubpath = subpath.replace(/\.es\.js$/, "");
      const asMatch = /^(\S+)\s+as\s+(\S+)$/.exec(piece);
      if (asMatch !== null && asMatch[1] !== undefined && asMatch[2] !== undefined) {
        locals.set(asMatch[2], { subpath: exportSubpath, imported: asMatch[1] });
      } else {
        locals.set(piece, { subpath: exportSubpath, imported: piece });
      }
    }
  }
  const exports = new Map<string, PhosphorBinding>();
  const exportBlock = /export\s*\{([\s\S]+?)\}\s*;/.exec(indexSource)?.[1];
  if (exportBlock === undefined) return exports;
  for (const part of exportBlock.split(",")) {
    const piece = part.trim();
    if (piece === "") continue;
    const asMatch = /^(\S+)\s+as\s+(\S+)$/.exec(piece);
    const localName = asMatch !== null ? asMatch[1] : piece;
    const exportName = asMatch !== null ? asMatch[2] : piece;
    const target = localName === undefined ? undefined : locals.get(localName);
    if (target !== undefined && exportName !== undefined) exports.set(exportName, target);
  }
  return exports;
}

export function rewritePhosphorImports(code: string, exportMap: ReadonlyMap<string, PhosphorBinding>): string | null {
  if (!code.includes("@phosphor-icons/react")) return null;
  const rewritten = code.replace(IMPORT_STATEMENT, (full, body: string) => {
    const bySubpath = new Map<string, string[]>();
    for (const raw of body.split(",")) {
      const item = raw.trim();
      if (item === "") continue;
      if (/^type\s+/.test(item)) return full;
      const asMatch = /^(\S+)\s+as\s+(\S+)$/.exec(item);
      const importedName = asMatch !== null ? asMatch[1] : item;
      const localName = asMatch !== null ? asMatch[2] : item;
      const target = importedName === undefined ? undefined : exportMap.get(importedName);
      if (target === undefined || localName === undefined) return full;
      const specifier = target.imported === localName ? localName : `${target.imported} as ${localName}`;
      const list = bySubpath.get(target.subpath) ?? [];
      list.push(specifier);
      bySubpath.set(target.subpath, list);
    }
    if (bySubpath.size === 0) return full;
    return Array.from(bySubpath, ([subpath, specifiers]) =>
      `import { ${specifiers.join(", ")} } from "@phosphor-icons/react/dist/${subpath}";`).join("\n");
  });
  return rewritten === code ? null : rewritten;
}

/** Rewrite static `@phosphor-icons/react` barrel imports to direct icon modules so dev doesn't bundle 6+ MB of unused icons. */
export function phosphorIcons(frontendRoot: string): Plugin {
  const indexPath = resolve(frontendRoot, "node_modules", "@phosphor-icons", "react", "dist", "index.es.js");
  const exportMap = buildPhosphorExportMap(readFileSync(indexPath, "utf8"));
  return {
    name: "sharppy-phosphor-icons",
    config: () => ({ optimizeDeps: { exclude: ["@phosphor-icons/react"] } }),
    transform(code, id) {
      if (!/[\\/]src[\\/].*\.[jt]sx?(?:\?.*)?$/.test(id)) return null;
      const next = rewritePhosphorImports(code, exportMap);
      return next === null ? null : { code: next, map: null };
    },
  };
}
