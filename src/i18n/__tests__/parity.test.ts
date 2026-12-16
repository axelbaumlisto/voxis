import { describe, it, expect, beforeAll } from "vitest";
import i18next from "i18next";
import en from "../locales/en.json";
import ru from "../locales/ru.json";

/**
 * i18n locale parity guard.
 *
 * Flattens both locale JSON trees to dotted key paths and asserts the key sets
 * are identical. This catches any key added to one locale but not the other
 * (onboarding.*, nav.hide, settings.options.*, aria labels, everything) —
 * the settingsRegistry test only walks SETTINGS_REGISTRY, not the JSON files,
 * so this is the single source-of-truth parity gate for ALL keys.
 */
function flatten(obj: Record<string, unknown>, prefix = ""): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      keys.push(...flatten(v as Record<string, unknown>, path));
    } else {
      keys.push(path);
    }
  }
  return keys;
}

function flattenEntries(
  obj: Record<string, unknown>,
  prefix = ""
): Array<[string, string]> {
  const entries: Array<[string, string]> = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      entries.push(...flattenEntries(v as Record<string, unknown>, path));
    } else {
      entries.push([path, String(v)]);
    }
  }
  return entries;
}

describe("i18n locale parity (en <-> ru)", () => {
  const enKeys = new Set(flatten(en as Record<string, unknown>));
  const ruKeys = new Set(flatten(ru as Record<string, unknown>));

  it("has no keys present only in en.json", () => {
    const enOnly = [...enKeys].filter((k) => !ruKeys.has(k)).sort();
    expect(enOnly, `en-only keys: ${enOnly.join(", ")}`).toEqual([]);
  });

  it("has no keys present only in ru.json", () => {
    const ruOnly = [...ruKeys].filter((k) => !enKeys.has(k)).sort();
    expect(ruOnly, `ru-only keys: ${ruOnly.join(", ")}`).toEqual([]);
  });

  it("has identical key sets in both locales", () => {
    expect([...enKeys].sort()).toEqual([...ruKeys].sort());
  });
});

describe("Settings copy pass (EN/RU)", () => {
  const enEntries = flattenEntries(en as Record<string, unknown>);
  const ruEntries = flattenEntries(ru as Record<string, unknown>);

  it("removes orphan settings.backendDesc key", () => {
    expect(enKeysHas("settings.backendDesc")).toBe(false);
    expect(ruKeysHas("settings.backendDesc")).toBe(false);
  });

  function enKeysHas(key: string) {
    return flatten(en as Record<string, unknown>).includes(key);
  }
  function ruKeysHas(key: string) {
    return flatten(ru as Record<string, unknown>).includes(key);
  }

  it("contains no internal enum/jargon or foreign example leaks", () => {
    for (const [key, value] of [...enEntries, ...ruEntries]) {
      expect(value, `${key} leaks preserve_limit`).not.toContain(
        "preserve_limit"
      );
      expect(value, `${key} leaks Hold (legacy)`).not.toMatch(
        /Hold \(legacy\)/i
      );
      expect(value, `${key} leaks check microphone permission`).not.toMatch(
        /check microphone permission/i
      );
      expect(value, `${key} leaks /Users/ profile path`).not.toContain(
        "/Users/"
      );
    }
    // The Russian dictionary example belongs only in the Russian locale.
    expect(
      (en as { dictionary: { sourcePlaceholder: string } }).dictionary
        .sourcePlaceholder
    ).toBe("Source word (e.g., solid)");
    expect(
      (en as { settings: { localModels: { translateUnsupported: string } } })
        .settings.localModels.translateUnsupported
    ).toBe("English translation: not supported");
  });

  it("fixes Russian ready status punctuation", () => {
    const ready = (ru as { status: { ready: string } }).status.ready;
    expect(ready).toMatch(/^Готов\.\s+Нажмите /);
    expect(ready).not.toMatch(/^Готов\s{2}/);
  });

  it("uses OS-aware profile export placeholders", () => {
    const settings = (en as {
      settings: {
        profileExportPlaceholderUnix: string;
        profileExportPlaceholderWindows: string;
      };
    }).settings;
    expect(settings.profileExportPlaceholderUnix).toMatch(/^~\//);
    expect(settings.profileExportPlaceholderUnix).not.toMatch(/^\/Users\//);
    expect(settings.profileExportPlaceholderWindows).toContain("\\Users\\");
  });
});

describe("pluralization 0/1/2/5 (EN/RU)", () => {
  let enT: i18next.i18n;
  let ruT: i18next.i18n;

  beforeAll(async () => {
    enT = i18next.createInstance();
    await enT.init({
      lng: "en",
      resources: { en: { translation: en } },
      interpolation: { escapeValue: false },
    });
    ruT = i18next.createInstance();
    await ruT.init({
      lng: "ru",
      resources: { ru: { translation: ru } },
      interpolation: { escapeValue: false },
    });
  });

  it("pluralizes history/dictionary entry counts in EN", () => {
    expect(enT.t("history.description", { count: 0 })).toContain("0 entries");
    expect(enT.t("history.description", { count: 1 })).toContain("1 entry");
    expect(enT.t("history.description", { count: 2 })).toContain("2 entries");
    expect(enT.t("history.description", { count: 5 })).toContain("5 entries");

    expect(enT.t("dictionary.description", { count: 0 })).toContain("0 entries");
    expect(enT.t("dictionary.description", { count: 1 })).toContain("1 entry");
    expect(enT.t("dictionary.description", { count: 2 })).toContain("2 entries");
    expect(enT.t("dictionary.description", { count: 5 })).toContain("5 entries");

    expect(enT.t("dictionary.seenCount", { count: 1 })).toBe("Seen 1 time");
    expect(enT.t("dictionary.seenCount", { count: 2 })).toBe("Seen 2 times");
  });

  it("pluralizes history/dictionary entry counts in RU (0/1/2/5)", () => {
    expect(ruT.t("history.description", { count: 0 })).toContain("0 записей");
    expect(ruT.t("history.description", { count: 1 })).toContain("1 запись");
    expect(ruT.t("history.description", { count: 2 })).toContain("2 записи");
    expect(ruT.t("history.description", { count: 5 })).toContain("5 записей");

    expect(ruT.t("dictionary.description", { count: 0 })).toContain("0 записей");
    expect(ruT.t("dictionary.description", { count: 1 })).toContain("1 запись");
    expect(ruT.t("dictionary.description", { count: 2 })).toContain("2 записи");
    expect(ruT.t("dictionary.description", { count: 5 })).toContain("5 записей");

    expect(ruT.t("dictionary.seenCount", { count: 1 })).toBe("Встречено 1 раз");
    expect(ruT.t("dictionary.seenCount", { count: 2 })).toBe("Встречено 2 раза");
    expect(ruT.t("dictionary.seenCount", { count: 5 })).toBe("Встречено 5 раз");
  });
});
