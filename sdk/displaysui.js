// Compatibility entry point for the session's native display identifier.
// Isolated apps do not have a display service or a session scene.
import { createStore } from './store.js';
import { nativeAppRequest } from './nativeappmodel.js';

export const IDENTIFY_MS = 2000;
export const identifying = createStore(null);
export function identifyDisplays(ids) {
  if (typeof __AXIA_APP_HOST__ !== 'undefined' && __AXIA_APP_HOST__) return false;
  return !!nativeAppRequest(lord.nativeApps, { cmd: 'displayIdentify', ids: ids ?? null })?.shown;
}
