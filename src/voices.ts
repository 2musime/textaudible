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
