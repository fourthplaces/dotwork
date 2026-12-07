// Typed control-ID codec for Paperclip Inspector controls.
//
// Centralizes encoding/decoding of the 6 `pc.*` control scopes (`prop`, `arg`,
// optional record add/remove `optprop`/`optarg`, and discriminated-union branch
// switch `unionprop`/`unionarg`) so builders and mutation routers never slice
// string prefixes ad hoc.

export const PC_PROP_PREFIX = 'pc.prop:';
export const PC_ARG_PREFIX = 'pc.arg:';
export const PC_OPTPROP_PREFIX = 'pc.optprop:';
export const PC_OPTARG_PREFIX = 'pc.optarg:';
export const PC_UNIONPROP_PREFIX = 'pc.unionprop:';
export const PC_UNIONARG_PREFIX = 'pc.unionarg:';

export type PcControlTarget =
  | { kind: 'prop'; prop: string; path: string[] }
  | { kind: 'arg'; arg: string; path: string[] }
  | { kind: 'optprop'; prop: string }
  | { kind: 'optarg'; arg: string }
  | { kind: 'unionprop'; prop: string; discriminator: string }
  | { kind: 'unionarg'; arg: string; discriminator: string };

/** Encode a structured [`PcControlTarget`] into its stable wire control ID. */
export function encodePcControlId(target: PcControlTarget): string {
  switch (target.kind) {
    case 'prop':
      return `${PC_PROP_PREFIX}${[target.prop, ...target.path].join('.')}`;
    case 'arg':
      return `${PC_ARG_PREFIX}${[target.arg, ...target.path].join('.')}`;
    case 'optprop':
      return `${PC_OPTPROP_PREFIX}${target.prop}`;
    case 'optarg':
      return `${PC_OPTARG_PREFIX}${target.arg}`;
    case 'unionprop':
      return `${PC_UNIONPROP_PREFIX}${target.prop}:${target.discriminator}`;
    case 'unionarg':
      return `${PC_UNIONARG_PREFIX}${target.arg}:${target.discriminator}`;
  }
}

/** Parse a `pc.*` inspector control ID into a typed [`PcControlTarget`], or `null` if not owned. */
export function parsePcControlId(controlId: string): PcControlTarget | null {
  if (controlId.startsWith(PC_OPTPROP_PREFIX)) {
    const prop = controlId.slice(PC_OPTPROP_PREFIX.length);
    return prop ? { kind: 'optprop', prop } : null;
  }
  if (controlId.startsWith(PC_OPTARG_PREFIX)) {
    const arg = controlId.slice(PC_OPTARG_PREFIX.length);
    return arg ? { kind: 'optarg', arg } : null;
  }
  if (controlId.startsWith(PC_UNIONPROP_PREFIX)) {
    const [prop, discriminator] = controlId.slice(PC_UNIONPROP_PREFIX.length).split(':');
    return prop && discriminator ? { kind: 'unionprop', prop, discriminator } : null;
  }
  if (controlId.startsWith(PC_UNIONARG_PREFIX)) {
    const [arg, discriminator] = controlId.slice(PC_UNIONARG_PREFIX.length).split(':');
    return arg && discriminator ? { kind: 'unionarg', arg, discriminator } : null;
  }
  if (controlId.startsWith(PC_ARG_PREFIX)) {
    const segments = controlId.slice(PC_ARG_PREFIX.length).split('.').filter(Boolean);
    const [arg, ...path] = segments;
    return arg ? { kind: 'arg', arg, path } : null;
  }
  if (controlId.startsWith(PC_PROP_PREFIX)) {
    const segments = controlId.slice(PC_PROP_PREFIX.length).split('.').filter(Boolean);
    const [prop, ...path] = segments;
    return prop ? { kind: 'prop', prop, path } : null;
  }
  return null;
}
