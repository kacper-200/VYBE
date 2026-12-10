// Minimal i18n: English text is the key; Polish comes from the dictionary.
// Missing translations fall back to English, so nothing ever renders empty.
import { PL } from "./i18n.pl";

export type Lang = "en" | "pl";
export type LangSetting = "auto" | Lang;

let current: Lang = "en";

export function resolveLang(setting: LangSetting | undefined): Lang {
  if (setting === "en" || setting === "pl") return setting;
  const nav = (navigator.languages?.[0] ?? navigator.language ?? "en").toLowerCase();
  return nav.startsWith("pl") ? "pl" : "en";
}

export function setLang(lang: Lang) {
  current = lang;
  document.documentElement.lang = lang;
}

export function getLang(): Lang {
  return current;
}

/** Translate `text`, filling `{name}` placeholders from `vars`. */
export function t(text: string, vars?: Record<string, string | number>): string {
  let out = current === "pl" ? (PL[text] ?? text) : text;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) out = out.split(`{${k}}`).join(String(v));
  }
  return out;
}

/** Dynamic messages from the backend: "English with {x}" -> Polish. */
const PATTERNS: [RegExp, string][] = [
  [/^(.+) types (.+) on your keyboard \(AltGr = Ctrl\+Alt\), so it would block typing\. Pick another shortcut\.$/, "$1 wpisuje $2 na Twojej klawiaturze (AltGr = Ctrl+Alt), więc blokowałby pisanie. Wybierz inny skrót."],
  [/^(.+) is already used by another app — pick another shortcut$/, "$1 jest już używany przez inną aplikację — wybierz inny skrót"],
  [/^Same shortcut as "(.+)"$/, "Taki sam skrót jak „$1”"],
  [/^Invalid shortcut "(.+)": .*$/, "Nieprawidłowy skrót „$1”"],
  [/^Could not change "Start with Windows": (.*)$/, "Nie udało się zmienić „Uruchamiaj z Windows”: $1"],
  [/^Update check failed: (.*)$/, "Nie udało się sprawdzić aktualizacji: $1"],
  [/^Could not start YouTube Music: (.*)$/, "Nie udało się uruchomić YouTube Music: $1"],
  [/^Windows media session unavailable: (.*)$/, "Sesja multimediów Windows niedostępna: $1"],
];

/** Translate a message that came from the backend (status text, error). */
export function tMsg(text: string | null | undefined): string {
  if (!text) return "";
  if (current !== "pl") return text;
  if (PL[text]) return PL[text];
  for (const [re, pl] of PATTERNS) if (re.test(text)) return text.replace(re, pl);
  return text;
}

/** Polish plural for counts ("1 utwór", "2 utwory", "5 utworów"). */
export function plural(n: number, one: string, few: string, many: string, enOne: string, enMany: string): string {
  if (current !== "pl") return `${n} ${n === 1 ? enOne : enMany}`;
  const mod10 = n % 10;
  const mod100 = n % 100;
  const word = n === 1 ? one : mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14) ? few : many;
  return `${n} ${word}`;
}
