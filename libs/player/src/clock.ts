// Player time and the controls a host sends, kept so any frame can be made again: `renderFrameAt(t)`
// is a fresh session that replays every control timed at or before `t`, evaluated at `clockAt(t)`.
// The clocks follow dotwork-player-ffi: transition time always advances; the cue clock only while
// playing; ambient time only while playing and not calm.

import type { ReaderClock, ReaderRollMode, ReaderTransition } from '@dotwork/render-host/player-wasm';
import type { SlotInputJson } from './bundle.ts';

/** dotwork-player-ffi `MAX_STEP_SECS`: a stalled frame loop advances time at most this much per frame. */
export const MAX_STEP_SECS = 0.25;

export type Control =
  | { kind: 'param'; id: string; value: unknown }
  | { kind: 'role'; role: string; color: string }
  | { kind: 'slot'; id: string; value: SlotInputJson }
  | { kind: 'scene'; id: string; transition: ReaderTransition | null; brushwork?: Record<string, unknown> | null }
  | { kind: 'state'; node: string; layer: string; state: string }
  | { kind: 'cue'; id: string; source: 'host' | 'crossing' | 'interaction' }
  | { kind: 'driver'; id: string; value: number | boolean }
  | { kind: 'roll'; seed: string; mode: ReaderRollMode }
  | { kind: 'highlight'; ids: string[] | null }
  | { kind: 'playing'; value: boolean }
  | { kind: 'calm'; value: boolean }
  | { kind: 'reset' };

export interface TimedControl {
  at: number;
  seq: number;
  control: Control;
}

const INPUT = new Set(['param', 'role', 'slot', 'scene', 'state', 'cue', 'driver', 'roll', 'highlight']);

export class Timeline {
  private list: TimedControl[] = [];
  private seq = 0;
  /** Controls before this time were dropped (`historySecs`); frames earlier than it can't be made. */
  floor = 0;

  // O(1) running clock head so live playback never scans the full control log per frame.
  private baseAt = 0;
  private basePlaying: boolean;
  private baseCalm: boolean;
  private baseCue = 0;
  private baseAmbient = 0;
  private baseLastInput: number | null = null;
  private headAt = 0;
  private headPlaying: boolean;
  private headCalm: boolean;
  private headCue = 0;
  private headAmbient = 0;
  private headLastInput: number | null = null;

  constructor(
    readonly initial: { playing: boolean; calm: boolean },
    readonly historySecs: number | null = null,
  ) {
    this.basePlaying = initial.playing;
    this.baseCalm = initial.calm;
    this.headPlaying = initial.playing;
    this.headCalm = initial.calm;
  }

  get controls(): readonly TimedControl[] {
    return this.list;
  }

  push(at: number, control: Control): TimedControl {
    const last = this.list.at(-1);
    if (last && at < last.at) at = last.at; // time only moves forward
    if (control.kind === 'driver') {
      // A held driver re-sent with the same value changes nothing; keep one.
      for (let i = this.list.length - 1; i >= 0; i--) {
        const c = this.list[i]!.control;
        if (c.kind === 'driver' && c.id === control.id) {
          if (c.value === control.value) return this.list[i]!;
          break;
        }
      }
    }
    const dt = at - this.headAt;
    if (this.headPlaying) this.headCue += dt;
    if (this.headPlaying && !this.headCalm) this.headAmbient += dt;
    this.headAt = at;
    if (control.kind === 'playing') this.headPlaying = control.value;
    else if (control.kind === 'calm') this.headCalm = control.value;
    if (INPUT.has(control.kind)) this.headLastInput = at;

    const timed = { at, seq: this.seq++, control };
    this.list.push(timed);
    if (this.historySecs !== null) this.trim(at - this.historySecs);
    return timed;
  }

  /** Controls timed in `(from, to]` (or `[0, to]` when `from` is null), in order. */
  between(from: number | null, to: number): TimedControl[] {
    return this.list.filter((c) => (from === null ? true : c.at > from) && c.at <= to);
  }

  private trim(before: number): void {
    // Playing/calm survive as the state at the cut, so clocks stay exact after pruning old entries.
    if (before <= this.floor) return;
    this.floor = before;
    let cut = 0;
    while (cut < this.list.length && this.list[cut]!.at < before) {
      const { at, control } = this.list[cut]!;
      const dt = at - this.baseAt;
      if (this.basePlaying) this.baseCue += dt;
      if (this.basePlaying && !this.baseCalm) this.baseAmbient += dt;
      this.baseAt = at;
      if (control.kind === 'playing') this.basePlaying = control.value;
      else if (control.kind === 'calm') this.baseCalm = control.value;
      if (INPUT.has(control.kind)) this.baseLastInput = at;
      cut += 1;
    }
    if (cut > 0) {
      this.list.splice(0, cut);
    }
  }

  canReplay(t: number): boolean {
    return this.historySecs === null || t >= this.floor;
  }

  /** The clocks at player time `t` (O(1) at the live head, exact replay for past timestamps). */
  clockAt(t: number): ReaderClock {
    if (t >= this.headAt) {
      const dt = t - this.headAt;
      const cue = this.headPlaying ? this.headCue + dt : this.headCue;
      const ambient = this.headPlaying && !this.headCalm ? this.headAmbient + dt : this.headAmbient;
      return {
        transition_secs: t,
        cue_clock: { mode: this.headPlaying ? 'free_running' : 'paused', secs: cue },
        ambient_secs: ambient,
        since_last_input_secs: this.headLastInput === null ? t : t - this.headLastInput,
        calm: this.headCalm,
      };
    }
    let playing = this.basePlaying;
    let calm = this.baseCalm;
    let cue = this.baseCue;
    let ambient = this.baseAmbient;
    let lastInput: number | null = this.baseLastInput;
    let prev = this.baseAt;
    for (const { at, control } of this.list) {
      if (at > t) break;
      if (playing) cue += at - prev;
      if (playing && !calm) ambient += at - prev;
      prev = at;
      if (control.kind === 'playing') playing = control.value;
      else if (control.kind === 'calm') calm = control.value;
      if (INPUT.has(control.kind)) lastInput = at;
    }
    if (playing) cue += t - prev;
    if (playing && !calm) ambient += t - prev;
    return {
      transition_secs: t,
      cue_clock: { mode: playing ? 'free_running' : 'paused', secs: cue },
      ambient_secs: ambient,
      since_last_input_secs: lastInput === null ? t : t - lastInput,
      calm,
    };
  }
}

/** Cues a driver move crosses: `at_progress` between the old and new value, in the cue's direction. */
export function crossedCues(
  cues: ReadonlyArray<{ id: string; at_progress?: number | null; crossing?: string | null }>,
  prev: number,
  value: number,
): string[] {
  const out: string[] = [];
  for (const cue of cues) {
    const at = cue.at_progress;
    if (typeof at !== 'number') continue;
    const forward = prev < at && value >= at;
    const backward = prev > at && value <= at;
    const dir = cue.crossing ?? 'forward';
    if ((dir === 'forward' && forward) || (dir === 'backward' && backward) || (dir === 'both' && (forward || backward))) {
      out.push(cue.id);
    }
  }
  return out;
}
