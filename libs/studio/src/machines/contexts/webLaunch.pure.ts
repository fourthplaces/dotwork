import { defineWebLaunchPure, type WebLaunchSnapshot } from './webLaunch.gen.ts';

export const webLaunchPure = defineWebLaunchPure({
  boot: {
    properties: {
      'ready always holds a resolved session and failed always carries an error'(
        _before,
        after: WebLaunchSnapshot,
      ) {
        if (after.boot.state === 'ready') {
          return after.bootData.session !== null && after.bootData.error === null;
        }
        if (after.boot.state === 'failed') {
          return after.bootData.session === null && (after.bootData.error ?? '').length > 0;
        }
        return true;
      },
    },
  },
  views: {
    ui(st, data) {
      return {
        phase: st.state,
        session: data.session,
        error: data.error,
      };
    },
  },
});
