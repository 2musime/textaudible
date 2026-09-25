/**
 * Friendly names for voice keys. Kokoro keys read `<accent><gender>_<name>`:
 * `a` is American, `b` British. The key stays the stored value; only the
 * label changes.
 */
const ACCENT: Record<string, string> = { a: "US", b: "UK" };

export function voiceLabel(key: string): string {
  const m = /^([a-z])([fm])_(.+)$/.exec(key);
  if (!m) return key;
  const name = m[3].charAt(0).toUpperCase() + m[3].slice(1);
  const accent = ACCENT[m[1]];
  return accent ? `${name} (${accent})` : name;
}

const LANGUAGE: Record<string, string> = { a: "American English", b: "British English" };
const GENDER: Record<string, string> = { f: "female voice", m: "male voice" };

/** Facts only, from the key: accent and voice type. No invented traits. */
export function voiceMeta(key: string): string {
  const m = /^([a-z])([fm])_/.exec(key);
  if (!m) return "";
  return [LANGUAGE[m[1]], GENDER[m[2]]].filter(Boolean).join(", ");
}
