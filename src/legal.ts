import termsHtml from "../LICENSE.md?html";
import termsRaw from "../LICENSE.md?raw";
import privacyHtml from "../docs/legal/PRIVACY.md?html";
import privacyRaw from "../docs/legal/PRIVACY.md?raw";
import aupHtml from "../docs/legal/ACCEPTABLE-USE.md?html";
import aupRaw from "../docs/legal/ACCEPTABLE-USE.md?raw";

export interface LegalDoc {
  key: "terms" | "privacy" | "acceptable-use";
  title: string;
  version: string;
  html: string;
}

/** Each document states "Version N.N" near its top. */
function versionOf(raw: string): string {
  return /Version\s+([0-9]+(?:\.[0-9]+)*)/.exec(raw)?.[1] ?? "unversioned";
}

export const LEGAL_DOCS: LegalDoc[] = [
  { key: "terms", title: "Terms of Use", version: versionOf(termsRaw), html: termsHtml },
  { key: "privacy", title: "Privacy Policy", version: versionOf(privacyRaw), html: privacyHtml },
  {
    key: "acceptable-use",
    title: "Acceptable Use Policy",
    version: versionOf(aupRaw),
    html: aupHtml,
  },
];

/**
 * What an acceptance records. Any document changing version changes this,
 * which asks the user to accept again.
 */
export const LEGAL_VERSION = LEGAL_DOCS.map((d) => `${d.key}-${d.version}`).join(",");
