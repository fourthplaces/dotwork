/** Style words for the stroke painter. What a look does not say is as plain. */
export interface StrokeLook {
  mark?: string;
  blend?: string;
  ground?: readonly number[];
  [word: string]: string | number | readonly number[] | undefined;
}

/** A look that says its ground. */
export type GroundedStrokeLook = StrokeLook & { ground: readonly number[] };

export const PAINT_STUDIES: Readonly<
  Record<'fine' | 'flowing' | 'impasto' | 'living', Readonly<GroundedStrokeLook>>
>;
export const STUDY_SCENE: Readonly<{ flecks: boolean; trailScale: number }>;
export const LOOKS: Record<'paint' | 'dots', { tail: number; wear: GroundedStrokeLook }>;

export const DEFAULT_FILTER: string;
export const FILTERS: Record<string, { label: string; wear: Readonly<StrokeLook> }>;
export const FILTER_GROUPS: { label: string; keys: string[] }[];
export const FILTER_KEYS: string[];

/** A copy of the look on this ground, with no history. The look given is not written. */
export function onStrokeGround(
  wear: Readonly<StrokeLook>,
  ground: readonly number[]
): GroundedStrokeLook;

/** One look on the way to another, u from 0 to 1. Returns `to` itself at the end or with no `from`. */
export function mixStrokeLook(
  from: Readonly<GroundedStrokeLook> | null | undefined,
  to: GroundedStrokeLook,
  u: number
): GroundedStrokeLook;
