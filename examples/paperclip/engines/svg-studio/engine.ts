// Pure custom engine entry for `custom/svg-studio`.
// Proves Dotwork's Lego Inspector, virtual sub-layers, style cues, .svg drop, and production
// export work out-of-the-box for any custom engine with zero Rust/Studio/UI core changes.

import { defineWebEngine } from '@dotwork/engine-kit';
import schema from './schema.json';
import { createSvgStudioSpec } from './spec.ts';

export default defineWebEngine(createSvgStudioSpec(schema));
