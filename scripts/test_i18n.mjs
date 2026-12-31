import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const i18nPath = path.resolve(import.meta.dirname, "../src/i18n.tsx");
const src = fs.readFileSync(i18nPath, "utf8");

// Extract LANGUAGES array codes
const langMatches = [...src.matchAll(/\{\s*code:\s*"([a-z]{2})"/g)].map((m) => m[1]);
assert.ok(langMatches.length >= 12, `Expected at least 12 languages, found ${langMatches.length}`);

// Extract EN_STRINGS keys
const enBlockMatch = src.match(/export const EN_STRINGS = \{([\s\S]*?)\} as const;/);
assert.ok(enBlockMatch, "Failed to find EN_STRINGS block");
const enKeys = [...enBlockMatch[1].matchAll(/^\s*([A-Za-z0-9_]+):\s*"/gm)].map((m) => m[1]);
assert.ok(enKeys.length > 50, `Expected >50 translation keys, found ${enKeys.length}`);

test("All declared LANGUAGES exist in TRANSLATIONS with complete non-empty keys", () => {
  for (const code of langMatches) {
    if (code === "en") continue;
    const blockRe = new RegExp(`\\n  ${code}: \\{([\\s\\S]*?)\\n  \\},`);
    const match = src.match(blockRe);
    assert.ok(match, `Missing TRANSLATIONS block for language '${code}'`);
    const keys = [...match[1].matchAll(/^\s*([A-Za-z0-9_]+):\s*"((?:[^"\\]|\\.)*)"/gm)];
    const map = new Map(keys.map((m) => [m[1], m[2]]));
    for (const k of enKeys) {
      assert.ok(map.has(k), `Language '${code}' missing key '${k}'`);
      assert.ok(map.get(k).trim().length > 0, `Language '${code}' has empty key '${k}'`);
    }
  }
});
