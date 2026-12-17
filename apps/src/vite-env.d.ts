interface ImportMetaEnv {
  readonly VITE_ARUNIKA_SERVER_PASSWORD?: string;
  readonly VITE_ARUNIKA_SERVER_USER?: string;
  [key: string]: string | boolean | number | undefined;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare module '*.css';
