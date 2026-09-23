/// <reference types="vite/client" />

/** Markdown rendered to HTML at build time (vite.config.ts). */
declare module "*.md?html" {
  const html: string;
  export default html;
}
