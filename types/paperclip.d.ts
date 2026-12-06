// Ambient fallback declaration for zero-ceremony direct Paperclip (`.pc`) imports,
// e.g. `import { HeroCard } from "./card.pc"`.
// When a sibling `<name>.d.pc.ts` is generated via `pc-react --dts` (with
// `allowArbitraryExtensions: true`), TypeScript automatically prefers that
// strongly-typed declaration over this fallback.
declare module '*.pc';
