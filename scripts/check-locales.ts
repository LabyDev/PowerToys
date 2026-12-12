/**
 * Checks that every translation file has the same keys.
 *
 * Collects every key used in any locale, then lists the keys each locale is
 * missing. Exits with code 1 when anything is missing, so it can gate a build.
 *
 * Run: `bun run check:locales`
 */
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const LOCALES_DIR = "src/core/translations/locales";

/** A parsed locale file: nested objects of strings. */
type LocaleTree = { [key: string]: string | LocaleTree };

/** Turns `{ a: { b: "x" } }` into `["a.b"]`, the dotted keys i18next uses. */
const flattenKeys = (tree: LocaleTree, prefix = ""): string[] =>
  Object.entries(tree).flatMap(([key, value]) =>
    typeof value === "object"
      ? flattenKeys(value, `${prefix}${key}.`)
      : [`${prefix}${key}`],
  );

// ---- Load every locale's keys ----

const keysByLocale: Record<string, Set<string>> = {};
const localeFiles = readdirSync(LOCALES_DIR).filter((f) => f.endsWith(".json"));

for (const file of localeFiles) {
  const tree = JSON.parse(
    readFileSync(join(LOCALES_DIR, file), "utf8"),
  ) as LocaleTree;

  keysByLocale[file.replace(".json", "")] = new Set(flattenKeys(tree));
}

// ---- Report what each locale is missing ----

const allKeys = new Set(
  Object.values(keysByLocale).flatMap((keys) => [...keys]),
);
let missingTotal = 0;

for (const [locale, keys] of Object.entries(keysByLocale)) {
  const missing = [...allKeys].filter((k) => !keys.has(k)).sort();
  missingTotal += missing.length;

  console.log(`${locale}: ${missing.length} missing`);
  missing.forEach((k) => console.log(`  ${k}`));
}

process.exit(missingTotal > 0 ? 1 : 0);
