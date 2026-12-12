// The panels that hang from the menu bar: the Control Center, the network panel and the tray. Each is a
// Rust scene view of the session (rust/axia-shell/src/native_view/control_center.rs, network_panel.rs,
// tray_panel.rs):
//   Control Center: dark mode, effects, brightness, sound, what is playing, the accent colour,
//                   Settings and Log Out;
//   network panel:  Wi-Fi, the networks in range and the password of the one being joined;
//   tray:           the icons of the applications that run in the background, and their menus.
// What stays here is what only JS can do:
//   - a bar button asks the session to open or close its panel (toggleControlCenter, toggleNetworkPanel);
//   - the session says when a panel opened or closed (barPanel, for the button's highlight): only one
//     is open at a time, so opening one closes the other;
//   - the playing app's entry (sdk/media.js nowPlaying) is passed to the Control Center, and its media
//     keys, Settings and Log Out come back as effects, like the network panel's "all networks".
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

// 'control' | 'network' | null: which panel hangs from the bar.
export const barPanel = createStore(null);
export const useControlCenter = () => useStore(barPanel) === 'control';
export const useNetworkPanel = () => useStore(barPanel) === 'network';
export const useTrayPanel = () => useStore(barPanel) === 'tray';

// Only what the panel draws; the entry's own functions stay here.
const publish = () => {
  const np = nowPlaying.get();
  command('playing', { info: np ? { title: np.title, artist: np.artist, cover: np.cover, playing: !!np.playing, pos: np.pos, duration: np.duration } : null });
};
nowPlaying.subscribe(() => { if (barPanel.get() === 'control') publish(); });

// area: the display of the menu bar it opens from (global coordinates); top: the height of that bar.
function toggle(panel, area, top, extra) {
  if (barPanel.get() === panel) { closeBarPanel(); return; }
  if (panel === 'control') publish();
  barPanel.set(command('open', { panel, area: { x: area.x, y: area.y, w: area.w, h: area.h }, top, ...extra }).open ? panel : null);
  globalThis.__lordNativeView?.();
}
export const toggleControlCenter = (area, top) => toggle('control', area, top);
// anchor: the right edge of the bar's network icon (global coordinates): the panel hangs from it.
export const toggleNetworkPanel = (area, top, anchor) => toggle('network', area, top, { anchor });
// the same for the tray button
export const toggleTrayPanel = (area, top, anchor) => toggle('tray', area, top, { anchor });
export function closeBarPanel() {
  if (!barPanel.get()) return;
  command('close');
  barPanel.set(null);
}
export const closeControlCenter = closeBarPanel;

const keys = { toggle: mediaToggle, next: mediaNext, prev: mediaPrev };
const state = (panel, open) => { if (open) barPanel.set(panel); else if (barPanel.get() === panel) barPanel.set(null); };
controlBridge.perform = (effect) => {
  const panel = effect.panel || 'control';
  if (effect.action === 'state') state(panel, !!effect.open);
  else if (panel === 'network') { if (effect.action === 'settings') wm.open('settings', { args: { section: 'network' } }); }
  else if (panel === 'tray') return;
  else if (effect.action === 'logout') logOut();
  else if (effect.action === 'settings') wm.open('settings');
  else keys[effect.action]?.();
};
