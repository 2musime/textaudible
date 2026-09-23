import helpHtml from "./content/help.md?html";

/** The user guide, bundled so it works offline like everything else. */
export default function HelpPage() {
  return (
    <article
      className="doc"
      // Bundled at build time from src/content/help.md (vite.config.ts).
      dangerouslySetInnerHTML={{ __html: helpHtml }}
    />
  );
}
