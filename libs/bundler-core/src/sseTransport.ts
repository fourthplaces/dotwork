/**
 * Shared SSE line-buffer frame parser for `@dotwork/bundler-core`.
 */

export interface SseFrame {
  event: string;
  data: string;
  id?: string;
}

/** Parse complete SSE frames from a mutable line buffer, returning `[frames, remainder]`. */
export function parseSseBuffer(
  buffer: string,
  state: { event: string; dataLines: string[]; id?: string },
): { frames: SseFrame[]; remainder: string } {
  const frames: SseFrame[] = [];
  let rest = buffer;
  let nlIdx: number;
  while ((nlIdx = rest.indexOf('\n')) !== -1) {
    const rawLine = rest.slice(0, nlIdx);
    rest = rest.slice(nlIdx + 1);
    const line = rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine;
    if (line === '') {
      if (state.dataLines.length > 0) {
        frames.push({
          event: state.event || 'message',
          data: state.dataLines.join('\n'),
          id: state.id,
        });
      }
      state.event = '';
      state.dataLines = [];
      state.id = undefined;
      continue;
    }
    if (line.startsWith(':')) continue;
    const colon = line.indexOf(':');
    const field = colon === -1 ? line : line.slice(0, colon);
    let value = colon === -1 ? '' : line.slice(colon + 1);
    if (value.startsWith(' ')) value = value.slice(1);
    if (field === 'event') {
      state.event = value.trim();
    } else if (field === 'data') {
      state.dataLines.push(value);
    } else if (field === 'id') {
      state.id = value;
    }
  }
  return { frames, remainder: rest };
}
