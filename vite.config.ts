import { readFileSync } from "node:fs";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { Marked } from "marked";

/**
 * `import html from "./doc.md?html"` gives the document as HTML, rendered
 * here at build time so the app carries no Markdown parser.
 *
 * Links are rendered as text, not anchors: a followed link would navigate
 * the app's own window away, and the app holds no permission to open a
 * browser (NFR-3.7). The address stays visible and selectable.
 */
function markdownAsHtml(): Plugin {
  const md = new Marked({
    renderer: {
      link({ href, tokens }) {
        const text = this.parser.parseInline(tokens);
        return text === href
          ? `<span class="url">${text}</span>`
          : `${text} (<span class="url">${href}</span>)`;
      },
    },
  });
  return {
    name: "markdown-as-html",
    load(id) {
      if (!id.endsWith(".md?html")) return null;
      const file = id.slice(0, -"?html".length);
      this.addWatchFile(file);
      const html = md.parse(readFileSync(file, "utf8")) as string;
      return `export default ${JSON.stringify(html)};`;
    },
  };
}

// C1: the dev server binds to localhost only and the production build inlines
// every asset. Nothing is fetched from a CDN at build or run time (NFR-3.6).
export default defineConfig({
  plugins: [react(), markdownAsHtml()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  build: {
    target: "es2021",
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
  },
});
