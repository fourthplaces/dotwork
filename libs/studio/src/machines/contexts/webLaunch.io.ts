import { defineWebLaunchIo, type WebSessionPayload } from './webLaunch.gen.ts';

export interface WebLaunchHostPort {
  readonly resolveSession: (signal: AbortSignal) => Promise<WebSessionPayload>;
}

export const webLaunchIo = defineWebLaunchIo<{ readonly launchHost: WebLaunchHostPort }>({
  effects: {
    async resolveSession(_input, ctx) {
      try {
        const session = await ctx.launchHost.resolveSession(ctx.signal);
        return ctx.ok(session);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'Failed to load Dotwork Studio.');
      }
    },
  },
});
