// Single source of truth lives in `paperclip-next/packages/pc-dom`.
// This workspace shim preserves `@dotwork/pc-dom` (`workspace:*`) and Wall 25
// without duplicating runtime implementation across repositories.
export * from "../../../../paperclip-next/packages/pc-dom/src/index.ts";
