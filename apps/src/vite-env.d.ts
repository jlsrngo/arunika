interface ImportMetaEnv {
  readonly VITE_ARUNAKI_SERVER_PASSWORD?: string;
  readonly VITE_ARUNAKI_SERVER_USER?: string;
  [key: string]: string | boolean | number | undefined;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare module '*.css';
