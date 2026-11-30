/** SproutCrew uses one minimalist light and dark palette: Alabaster & Rose.
 *  Legacy scheme keys from earlier builds are cleared on startup so upgrading users land cleanly on it. */
export const SCHEMES = [
  { id: "rose", name: "Alabaster & Rose", blurb: "Warm alabaster and obsidian with a rose accent.", swatches: ["#FDFCFB", "#161315", "#C82856", "#D97706", "#DC2626", "#15803D"] },
] as const;

export type SchemeId = (typeof SCHEMES)[number]["id"];
export const DEFAULT_SCHEME: SchemeId = "rose";

const OLD_SCHEME_KEY = "sproutcrew-scheme";
const OLD_PALETTE_KEY = "bff-palette";

/** Any stored value resolves to the single Alabaster & Rose palette. */
export function schemeFromStored(_v: string | null): SchemeId {
  return DEFAULT_SCHEME;
}

/** Clears legacy scheme/palette storage keys and returns Alabaster & Rose. */
export function loadScheme(): SchemeId {
  try {
    localStorage.removeItem(OLD_PALETTE_KEY);
    localStorage.removeItem(OLD_SCHEME_KEY);
  } catch {
    /* blocked storage is fine */
  }
  return DEFAULT_SCHEME;
}

/** Applies the single Alabaster & Rose palette to the document root. */
export function applyScheme(_id: SchemeId = DEFAULT_SCHEME, _save = true) {
  document.documentElement.dataset.scheme = DEFAULT_SCHEME;
  try {
    localStorage.removeItem(OLD_SCHEME_KEY);
  } catch {
    /* not kept, still applied */
  }
}
