// overview.jsx — the Overview, the same in every theme (docs/DESKTOPS.md): the windows of the desktop
// in view in a grid and, along the top, a strip with every desktop. Click a window to go to it, drag it
// to a desktop in the strip (or to the add button) to move it, add and remove desktops there. With
// Ctrl+Down it shows only the windows of the app in front, with no strip.
//
// Snap Assist (docs/WINDOWS.md, "Snapping") is a mode of it: after a window snaps, the free zones of
// its layout (Rust, lord.snap.assist) are offered one at a time, with the other windows of the desktop
// drawn smaller inside the zone (winmodel's grid). A click or Enter snaps that window there and goes on
// to the next free zone; Escape, a click elsewhere or nothing left to offer ends it.
//
// The windows are the real ones drawn smaller: WindowShell gives each one a transform (axia-server paints
// it from a cached raster, so no app redraws) and what you see is live. Other desktops in the strip are
// miniatures of their windows' frames with the app icon, over the wallpaper: their windows aren't drawn.
//
// The strip, the titles, the outline and what is dragged are a native view (rust/axia-shell/src/native_view/
// overview.rs) over the whole screen; it takes the pointer and sends back what was chosen (choose() below).
//
// A theme mounts <OverviewBackdrop /> below its windows and <OverviewChrome /> above them, inside its
// ThemeProvider. Nothing here runs unless it is open.
import { createElement as h, useEffect, useLayoutEffect, useRef } from 'react';
import { View, Text, addListener, mainDisplay, displayFor } from '@lordos/runtime';
import { createStore, useStore } from './store.js';
import { t } from './i18n.js';
import { useTheme } from './theme.js';
import { Layer } from './layers.js';
import { settings } from './settings.js';
import { windows, wm, getApp, workAreaOf, windowTitle, activeDesktop, desktopList, onActiveDesktop, onDesktopOf, overviewShowing, windowViews, setActiveDesktop, createDesktop, closeDesktop, snappedOn, setSnapAssistHook, setOverviewPlaces, sessionOverview } from './windows.js';
import { gridLayout } from './winmodel.js';
import { launcherIdOf } from './dock.js';
import { windowIcon, windowIconFacts } from './apps.js';
import { addRunner } from './nativeview.js';
import { syncNativeCatalog } from './nativecatalog.js';
import { overviewBridge } from './nativeoverview.js';
import { findWallpaper, wallpaperThumb } from './wallpapers.js';
import { clearTextFocus } from './components.jsx';

const own = (w) => !(getApp(w.id)?.builtin && !String(w.id).startsWith('linux#'));   // not the theme's panels

// null, or { app, list, places: Map id → { x, y, scale, w, h }, strip, area, assist }
// (assist: { id, zone, display, layout, target } in Snap Assist: `id` snapped to `zone`, offering `target`)
export const overview = createStore(null);
const hoverStore = createStore(null);      // the window under the pointer or the keyboard

// What the session says the Overview shows (rust/axia-shell/src/overview_model.rs) as the store holds it.
const hydrate = (r) => ({ app: r.app ?? null, list: r.list.map((id) => wm.get(id)).filter(Boolean), strip: r.strip, area: r.area, places: new Map(Object.entries(r.places)) });
// Snap Assist: the next free zone of the layout and the windows offered for it, or null.
function assistState(a) {
  const api = typeof lord !== 'undefined' && lord.snap;
  const snapped = wm.get(a.id);
  if (!api || !snapped || snapped.snapped !== a.zone || !onActiveDesktop(snapped)) return null;
  const target = api.assist(a.zone, snappedOn(a.display, a.id).map((w) => w.snapped), a.layout || [])[0];
  const area = target ? api.rect(target, workAreaOf(a.display)) : null;
  if (!area) return null;
  // most recent first; windows already placed in a layout on this display aren't offered
  const list = windows.get().filter((w) => own(w) && w.id !== a.id && !w.fullscreen && !w.pip && onActiveDesktop(w)
    && !(w.snapped && displayFor(w).id === a.display.id)).reverse().slice(0, 12);
  const places = gridLayout(list, area, wm.frame, 'assist');
  if (!places.size) return null;
  return { app: null, list: list.filter((w) => places.has(w.id)), strip: null, area, places, assist: { ...a, target } };
}
function openSnapAssist(a) {
  if (blocked() || overview.get()) return;
  const o = assistState(a);
  if (!o) return;
  clearTextFocus();
  overviewShowing.set(true);
  overview.set(o);
}
// The session keeps its own Overview up to date and says so (overviewBridge); only Snap Assist's is JS's.
const refresh = () => {
  const o = overview.get();
  if (!o?.assist) return;
  const next = assistState(o.assist);
  if (next) overview.set(next); else closeOverview();
};
// the session draws the windows smaller: it only needs where
overview.subscribe((o) => {
  const places = {};
  for (const [id, p] of o?.places || []) {
    const w = wm.get(id);
    if (!w) continue;
    const geo = wm.frame(w);
    places[id] = { dx: p.x - geo.x, dy: p.y - geo.y, scale: p.scale };
  }
  setOverviewPlaces(places);
});
overviewBridge.perform = (effect) => {
  const now = overview.get();
  if (now?.assist) return;
  if (!effect.state) {
    if (now) { overview.set(null); hoverStore.set(null); }
    return;
  }
  overview.set(hydrate(effect.state));
};
windows.subscribe(refresh);
activeDesktop.subscribe(refresh);
desktopList.subscribe(refresh);

// A fullscreen Linux app is presented above every layer: the overview wouldn't be seen.
const blocked = () => typeof lord !== 'undefined' && !!lord.wayland?.fullscreen?.();

export function openOverview({ app = null } = {}) {
  if (blocked()) return;
  if (overview.get()?.assist) closeOverview();
  syncNativeCatalog();
  clearTextFocus();                       // its keys are the overview's
  const r = sessionOverview('overviewOpen', app);
  if (!r) { sessionOverview('overviewClose'); return; }
  overview.set(hydrate(r));
}
export function closeOverview() {
  if (!overview.get()) return;
  sessionOverview('overviewClose');
  overview.set(null);
  hoverStore.set(null);
}
export function toggleOverview() { if (overview.get()) closeOverview(); else openOverview(); }
export const overviewOpen = () => !!overview.get();
// Only the windows of the app in front.
export function toggleAppWindows() {
  if (overview.get()) { closeOverview(); return; }
  const w = wm.get(wm.focused());
  if (w) openOverview({ app: launcherIdOf(w) });
}

function pick(id) {
  const a = overview.get()?.assist;
  closeOverview();
  if (a) {
    wm.snap(id, a.target, { display: a.display });
    wm.focus(id);
    openSnapAssist(a);                    // the next free zone, if any
    return;
  }
  wm.focus(id);
}

function drop(id, over) {
  const d = over === 'add' ? createDesktop() : over;
  if (d != null) wm.moveToDesktop(id, d);
}

// A minimized window's body when it has nothing else to show: its app icon and title. Inside the
// window's scaled node, so the sizes are divided by the scale.
export function OverviewPlaceholder({ win, scale }) {
  const th = useTheme();
  if (!useStore(windowViews, (v) => v.sets.placeholder.has(win.id))) return null;
  const Icon = windowIcon(win, getApp);
  return h(View, { style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, alignItems: 'center', justifyContent: 'center', gap: Math.round(10 / scale),
    padding: Math.round(12 / scale), backgroundColor: th.windowBg, borderRadius: win.maximized ? 0 : 8, overflow: 'hidden', pointerEvents: 'none' } },
  Icon ? h(Icon, { size: Math.round(48 / scale) }) : null,
  h(Text, { style: { maxWidth: '100%', fontSize: Math.round(13 / scale), color: th.textDim, whiteSpace: 'nowrap', textOverflow: 'ellipsis' } }, windowTitle(win)));
}

// The window's place in the overview, or null. WindowShell reads it.
export function useOverviewPlace(id) {
  return useStore(overview, (o) => o?.places.get(id) || null);
}

export function OverviewBackdrop() {
  const o = useStore(overview);
  if (!o) return null;
  const { area } = o;
  return h(View, { onClick: closeOverview, style: { position: 'absolute', left: area.x, top: area.y, width: area.w, height: area.h,
    backgroundColor: 'rgba(8,10,16,0.45)', alignItems: 'center', justifyContent: 'center' } },
  o.list.length ? null : h(Text, { style: { fontSize: 15, color: '#fff' } }, t('shell.desktops.empty')));
}

// What the user chose in the chrome (native_view/overview.rs): the effects its view sends back.
function choose(effect) {
  switch (effect.op) {
    case 'hover': hoverStore.set(effect.id ?? null); break;
    case 'pick': pick(effect.id); break;
    case 'drop': drop(effect.id, effect.over); break;
    case 'card': if (effect.id === activeDesktop.get()) closeOverview(); else setActiveDesktop(effect.id); break;
    case 'remove': closeDesktop(effect.id); break;
    case 'add': createDesktop(); break;
    case 'close': wm.close(effect.id); break;
    case 'backdrop': closeOverview(); break;
    default: break;
  }
}

// What the view draws: where each window goes, its title and icon, and the strip of desktops with
// a miniature of the windows on each (the other desktops' windows aren't drawn, only their frames).
function chromeArgs(o, all, active, th, focus) {
  const windowsOf = o.list.filter((w) => o.places.has(w.id)).map((w) => {
    const p = o.places.get(w.id);
    return { id: w.id, title: windowTitle(w), icon: windowIconFacts(w), x: p.x, y: p.y, w: p.w, h: p.h, ly: p.ly, lh: p.lh, maximized: !!w.maximized };
  });
  let strip = null;
  if (o.strip) {
    const s = settings.get(), d = mainDisplay();
    strip = {
      canRemove: o.strip.cards.length > 1, add: o.strip.add || null,
      wallpaper: wallpaperThumb(findWallpaper(th.wallpapers, s.wallpaper, s.wallpaperUser)),
      cards: o.strip.cards.map((c, index) => {
        const k = c.w / Math.max(1, d.w);
        const mine = all.filter((w) => !w.minimized && !w.pip && !w.fullscreen && own(w) && onDesktopOf(w, c.id));
        return { id: c.id, x: c.x, y: c.y, w: c.w, h: c.h, name: t('shell.desktops.name', { n: index + 1 }), active: c.id === active,
          windows: mine.map((w) => { const r = wm.frame(w); return { x: (r.x - d.x) * k, y: (r.y - d.y) * k, w: Math.max(10, r.w * k), h: Math.max(8, r.h * k), icon: windowIconFacts(w) }; }) };
      }),
    };
  }
  return { windows: windowsOf, strip, focus };
}

// The chrome is a native view over the whole screen: it takes the pointer, so the windows under it
// (drawn smaller by WindowShell) need no handlers of their own.
function NativeOverview({ o, th }) {
  const ref = useRef(null), state = useRef({ handle: 0, sent: '' });
  const all = useStore(windows), active = useStore(activeDesktop), focus = useStore(hoverStore);
  const json = JSON.stringify({ focused: true, args: chromeArgs(o, all, active, th, focus) });
  useLayoutEffect(() => {
    const s = state.current;
    s.handle = ref.current ? lord.nativeViews.mount(ref.current.id, 'shell:overview', json) : 0;
    s.sent = json;
    if (!s.handle) return undefined;
    const off = addRunner(s.handle, (effect) => { if (effect.kind === 'overview') { try { choose(effect); } catch (e) { console.error('overview:', e); } } });
    globalThis.__lordNativeView();
    return () => { off(); lord.nativeViews.unmount(s.handle); s.handle = 0; };
  }, []);
  useEffect(() => {
    const s = state.current;
    if (!s.handle || s.sent === json) return;
    s.sent = json;
    lord.nativeViews.facts(s.handle, json);
    globalThis.__lordNativeView();
  });
  return h(View, { ref, style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0 } });
}

export function OverviewChrome() {
  const o = useStore(overview);
  const th = useTheme();
  const open = !!o;
  useEffect(() => {
    if (!open) return undefined;
    return addListener('keydown', (e) => {
      if (e.key === 'Escape') { closeOverview(); return; }
      const list = overview.get()?.list || [];
      if (!list.length) return;
      const i = Math.max(0, list.findIndex((w) => w.id === hoverStore.get()));
      if (e.key === 'ArrowRight' || e.key === 'Tab') hoverStore.set(list[(i + 1) % list.length].id);
      else if (e.key === 'ArrowLeft') hoverStore.set(list[(i - 1 + list.length) % list.length].id);
      else if (e.key === 'Enter' && hoverStore.get()) pick(hoverStore.get());
    });
  }, [open]);
  if (!o) return null;
  return h(Layer, { name: 'overlay' }, h(NativeOverview, { o, th }));
}

setSnapAssistHook(openSnapAssist);
