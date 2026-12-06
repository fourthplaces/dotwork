import { useDispatch, useSelector } from '@fourthplaces/machine/react';
import type { DesktopEvent } from './events';
import type { DesktopState } from './state';

export const useDesktop = <T>(selector: (state: DesktopState) => T): T =>
  useSelector<DesktopState, T>(selector);

export const useDesktopSend = () => useDispatch<DesktopEvent>();
