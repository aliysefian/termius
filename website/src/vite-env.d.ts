/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_RELEASE_VERSION?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare module "virtual:docs-index" {
  const docs: {
    slug: string;
    title: string;
    description: string;
    section: string;
    order: number;
    headings: { depth: number; text: string; id: string }[];
  }[];
  export default docs;
}
