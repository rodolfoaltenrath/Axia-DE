// Control Center adapter. The panel is a Rust scene view of the session
// (rust/axia-shell/src/native_view/control_center.rs): dark mode, effects, brightness, sound, what is
// playing, the accent colour, Settings and Log Out. What stays here is what only JS can do:
//   - the menu bar button asks the session to open or close it (toggleControlCenter);
//   - the session says when it opened or closed (controlOpen, for the button's highlight);
//   - the playing app's entry (sdk/media.js nowPlaying) is passed to it, and its media keys,
//     Settings and Log Out come back as effects.
import { createStore, useStore } from './store.js';
import { nativeAppRequest } from './nativeappmodel.js';
import { controlBridge } from './nativecontrol.js';
import { nowPlaying, mediaToggle, mediaNext, mediaPrev } from './media.js';
import { wm } from './windows.js';
import { logOut } from './sessionrestore.jsx';
import './nativeview.js';

const command = (action, extra = {}) => {
  try { return nativeAppRequest(lord.nativeApps, { cmd: 'controlCenter', action, ...extra }) || {}; } catch (_) { return {}; }
};

export const controlOpen = createStore(false);
export const useControlCenter = () => useStore(controlOpen);

// Only what the panel draws; the entry's own functions stay here.
const publish = () => {
  const np = nowPlaying.get();
  command('playing', { info: np ? { title: np.title, artist: np.artist, cover: np.cover, playing: !!np.playing, pos: np.pos, duration: np.duration } : null });
};
nowPlaying.subscribe(() => { if (controlOpen.get()) publish(); });

// area: the display of the menu bar it opens from (global coordinates); top: the height of that bar.
export function toggleControlCenter(area, top) {
  if (controlOpen.get()) { closeControlCenter(); return; }
  publish();
  controlOpen.set(!!command('open', { area: { x: area.x, y: area.y, w: area.w, h: area.h }, top }).open);
  globalThis.__lordNativeView?.();
}
export function closeControlCenter() {
  if (!controlOpen.get()) return;
  command('close');
  controlOpen.set(false);
}

const keys = { toggle: mediaToggle, next: mediaNext, prev: mediaPrev };
controlBridge.perform = (effect) => {
  if (effect.action === 'state') controlOpen.set(!!effect.open);
  else if (effect.action === 'logout') logOut();
  else if (effect.action === 'settings') wm.open('settings');
  else keys[effect.action]?.();
};
