/** A list of per-mark flags or numbers, at least as long as the count of marks. */
export type MarkList = ArrayLike<number> | ArrayLike<boolean>;

/** A trusted, author-written behaviour over a set of marks. */
export interface ParticleBehavior<Mark = unknown, Environment = unknown> {
  /** Which marks it wants. Read once, at the binding. */
  readonly bound: MarkList;
  /** Its marks' depths; negative means none. Read once, at the binding. */
  readonly depth?: ArrayLike<number> | null;
  /** Called once per frame, before any pose. Read the shared environment here. */
  begin(time: number, environment: Environment): void;
  /** Writes over `mark`; should allocate nothing. */
  pose(index: number, mark: Mark): void;
}

/** A modifier or constraint, laid over what a mark's owner posed. */
export interface ParticleReaction<Mark = unknown, Environment = unknown> {
  /** The marks it is scoped to; every owned mark if absent. */
  readonly bound?: MarkList;
  begin?(time: number, environment: Environment): void;
  pose(index: number, mark: Mark): void;
}

export interface ParticleBehaviorEntry<Mark = unknown, Environment = unknown> {
  /** Unique across behaviours, modifiers and constraints. */
  name: string;
  part: ParticleBehavior<Mark, Environment>;
  /** Asked once, at the binding, of the marks the part wants. */
  eligible?(index: number): boolean;
}

export interface ParticleReactionEntry<Mark = unknown, Environment = unknown> {
  name: string;
  part: ParticleReaction<Mark, Environment>;
  /** Asked once, at the binding, of owned marks. */
  eligible?(index: number, owner: string): boolean;
}

export interface ParticleBehaviorOptions<Mark = unknown, Environment = unknown> {
  /** Asked once, at the binding, before any behaviour may own a mark. */
  eligible?(index: number, behavior: string): boolean;
  /** Run after the owner's pose, in listed order. */
  modifiers?: readonly ParticleReactionEntry<Mark, Environment>[];
  /** Run after all modifiers, in listed order. */
  constraints?: readonly ParticleReactionEntry<Mark, Environment>[];
}

export interface BoundParticleBehaviors<Mark = unknown, Environment = unknown> {
  readonly count: number;
  /** The behaviours' names, in priority order. */
  readonly names: readonly string[];
  /**
   * 0 for none, else one past the owner's place in `names`. A Uint8Array for up to 255
   * behaviours, a Uint32Array for more.
   */
  readonly owner: Uint8Array | Uint32Array;
  /** 1 where a mark is owned. */
  readonly bound: Uint8Array;
  /** The owners' depths, -1 where none; null if no owned mark has one. */
  readonly depth: Float32Array | null;
  ownerName(index: number): string | null;
  begin(time: number, environment: Environment): void;
  /** Poses an owned mark and returns true; leaves an unowned one untouched and returns false. */
  pose(index: number, mark: Mark): boolean;
}

/**
 * Binds behaviours to marks: each mark goes to the first listed behaviour that wants it and is
 * eligible. Throws on unnamed, repeated or incomplete entries.
 */
export function bindParticleBehaviors<Mark = unknown, Environment = unknown>(
  count: number,
  entries: readonly ParticleBehaviorEntry<Mark, Environment>[],
  options?: ParticleBehaviorOptions<Mark, Environment>
): BoundParticleBehaviors<Mark, Environment>;
