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
// ThemeProvider. The session manages native mounts; compatibility hosts use these components directly.
import { createElement as h, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { View, Text, mainDisplay, screen } from '@lordos/runtime';
import { createStore, useStore } from './store.js';
import { t } from './i18n.js';
import { useTheme, nativeShellPalette } from './theme.js';
import { Layer } from './layers.js';
import { settings } from './settings.js';
import { windows, wm, getApp, windowTitle, activeDesktop, desktopList, onDesktopOf, windowViews, setActiveDesktop, createDesktop, closeDesktop, setSnapAssistHook, setOverviewPlaces, sessionOverview, windowModelFacts, applyNativeWindowState } from './windows.js';
import { launcherIdOf } from './dock.js';
import { windowIcon, windowIconFacts } from './apps.js';
import { addRunner } from './nativeview.js';
import { syncNativeCatalog } from './nativecatalog.js';
import { overviewBridge } from './nativeoverview.js';
import { findWallpaper, wallpaperThumb, nativeWallpaperCatalog } from './wallpapers.js';
import { clearTextFocus } from './components.jsx';
import { nativeAppRequest } from './nativeappmodel.js';

const own = (w) => !(getApp(w.id)?.builtin && !String(w.id).startsWith('linux#'));   // not the theme's panels

// null, or { app, list, places: Map id → { x, y, scale, w, h }, strip, area, assist }
// (assist: { id, zone, display, layout, target } in Snap Assist: `id` snapped to `zone`, offering `target`)
export const overview = createStore(null);

// What the session says the Overview shows (rust/axia-shell/src/overview_model.rs) as the store holds it.
const hydrate = (r) => ({ app: r.app ?? null, list: r.list.map((id) => wm.get(id)).filter(Boolean), count: r.list.length, strip: r.strip, area: r.area, places: new Map(Object.entries(r.places)), nativeChrome: r.nativeChrome, nativePlaces: r.nativePlaces === true, nativeViewModel: r.nativeViewModel === true, nativeViewTheme: r.nativeViewTheme === true, nativeViewLive: r.nativeViewLive === true, nativeBackdrop: r.nativeBackdrop === true, nativePlaceholder: r.nativePlaceholder === true, nativePlaceholderResident: r.nativePlaceholderResident === true });
// Snap Assist: the next free zone of the layout and the windows offered for it, or null.
function startAssist(a) {
  if (typeof lord === 'undefined' || !lord.snap || !lord.nativeApps || !a.display) return null;
  const reply = nativeAppRequest(lord.nativeApps, { cmd: 'snapAssistOpen', id: a.id, zone: a.zone,
    display: a.display.id, layout: a.layout || [], facts: windowModelFacts() });
  if (reply.windowReply?.state) applyNativeWindowState(reply.windowReply);
  return reply.state ? { ...hydrate(reply.state), assist: { ...a, token: reply.token, target: reply.state.target } } : null;
}
function openSnapAssist(a) {
  if (blocked() || overview.get()) return;
  const o = startAssist(a);
  if (!o) return;
  clearTextFocus();
  overview.set(o);
}
// Both the normal Overview and Snap Assist receive changes from the session.
// the session draws the windows smaller: it only needs where
let previousNativePlaces = false;
overview.subscribe((o) => {
  const wasNative = previousNativePlaces;
  previousNativePlaces = !!o?.assist || !!o?.nativePlaces;
  if (previousNativePlaces || (wasNative && !o)) return;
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
    if (now) overview.set(null);
    return;
  }
  if (effect.focus) clearTextFocus();
  overview.set(hydrate(effect.state));
};
overviewBridge.assist = (effect) => {
  const current = overview.get();
  if (!current?.assist || current.assist.token !== effect.token) return;
  if (effect.windowReply?.state) applyNativeWindowState(effect.windowReply);
  if (!effect.state) {
    if (effect.nativeClosed) overview.set(null); else closeOverview();
    return;
  }
  overview.set({ ...hydrate(effect.state), assist: { ...current.assist, token: effect.nextToken ?? current.assist.token, target: effect.state.target } });
};
overviewBridge.openAssist = (effect) => {
  const display = screen.displays.find((d) => d.id === effect.display);
  if (!display || overview.get()) {
    const reply = nativeAppRequest(lord.nativeApps, { cmd: 'snapAssistClose', token: effect.token });
    if (reply.windowReply?.state) applyNativeWindowState(reply.windowReply);
    return;
  }
  if (effect.windowReply?.state) applyNativeWindowState(effect.windowReply);
  clearTextFocus();
  overview.set({ ...hydrate(effect.state), assist: { id: effect.id, zone: effect.zone, display, layout: effect.layout || [], token: effect.token, target: effect.state.target } });
};

// A fullscreen Linux app is presented above every layer: the overview wouldn't be seen.
const blocked = () => typeof lord !== 'undefined' && !!lord.wayland?.fullscreen?.();

function nativeOverviewCommand(action, app = null) {
  if (typeof lord === 'undefined' || !lord.windowList || !lord.nativeApps) return false;
  try {
    const reply = nativeAppRequest(lord.nativeApps, { cmd: 'shellOverviewCommand', action, app });
    if (reply?.handled) { globalThis.__lordNativeView?.(); return true; }
  } catch (_) { /* old host */ }
  return false;
}

export function openOverview({ app = null } = {}) {
  if (blocked()) return;
  syncNativeCatalog();
  if (nativeOverviewCommand('open', app)) return;
  if (overview.get()?.assist) closeOverview();
  clearTextFocus();                       // its keys are the overview's
  const r = sessionOverview('overviewOpen', app);
  if (!r) { sessionOverview('overviewClose'); return; }
  overview.set(hydrate(r));
}
export function closeOverview() {
  if (nativeOverviewCommand('close')) return;
  const current = overview.get();
  if (!current) return;
  if (current.assist) {
    const reply = nativeAppRequest(lord.nativeApps, { cmd: 'snapAssistClose', token: current.assist.token });
    if (reply.windowReply?.state) applyNativeWindowState(reply.windowReply);
  } else sessionOverview('overviewClose');
  overview.set(null);
}
export function toggleOverview() {
  if (!overview.get()) syncNativeCatalog();
  if (nativeOverviewCommand('toggle')) return;
  if (overview.get()) closeOverview(); else openOverview();
}
export const overviewOpen = () => !!overview.get();
// Only the windows of the app in front.
export function toggleAppWindows() {
  if (!overview.get()) syncNativeCatalog();
  if (nativeOverviewCommand('appToggle')) return;
  if (overview.get()) { closeOverview(); return; }
  const w = wm.get(wm.focused());
  if (w) openOverview({ app: launcherIdOf(w) });
}

function pick(id) {
  const a = overview.get()?.assist;
  closeOverview();
  if (a) {
    const reply = nativeAppRequest(lord.nativeApps, { cmd: 'snapAssistPick', id, anchor: a.id, zone: a.zone,
      target: a.target, display: a.display.id, layout: a.layout || [], facts: windowModelFacts() });
    if (reply.state) applyNativeWindowState(reply);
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
export function OverviewPlaceholder({ win, scale, resident = false }) {
  const shown = useStore(windowViews, (v) => v.sets.placeholder.has(win.id));
  if (!shown) return null;
  return h(PlaceholderContent, { win, scale, resident });
}

function PlaceholderContent({ win, scale, resident }) {
  const th = useTheme();
  const o = useStore(overview);
  const row = o?.nativeChrome?.find((w) => w.id === win.id);
  const icon = row?.icon;
  const palette = th[nativeShellPalette];
  // Custom React icons may not have an equivalent native drawing.
  const nativeIcon = icon?.kind === 'letter' && typeof icon.name === 'string'
    || icon?.kind === 'image' && typeof icon.path === 'string' && icon.path.length > 0 && icon.path.length <= 1024 && !icon.path.includes('\0');
  if (o?.nativePlaceholder && lord.windowList && th[nativeWallpaperCatalog] === th.wallpapers && th.wallpapers
    && palette && palette.windowBg === th.windowBg && palette.textDim === th.textDim
    && nativeIcon && typeof row.title === 'string' && scale >= 48 / 512) {
    if (resident && o.nativePlaceholderResident) return null;
    return h(NativePlaceholder, { id: win.id });
  }
  const Icon = windowIcon(win, getApp);
  return h(View, { style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, alignItems: 'center', justifyContent: 'center', gap: Math.round(10 / scale),
    padding: Math.round(12 / scale), backgroundColor: th.windowBg, borderRadius: win.maximized ? 0 : 8, overflow: 'hidden', pointerEvents: 'none' } },
  Icon ? h(Icon, { size: Math.round(48 / scale) }) : null,
  h(Text, { style: { maxWidth: '100%', fontSize: Math.round(13 / scale), color: th.textDim, whiteSpace: 'nowrap', textOverflow: 'ellipsis' } }, windowTitle(win)));
}

function NativePlaceholder({ id }) {
  const ref = useRef(null);
  useLayoutEffect(() => {
    const handle = ref.current ? lord.nativeViews.mount(ref.current.id, 'shell:overview-placeholder', JSON.stringify({ args: { id } }), lord.windowList) : 0;
    if (!handle) return undefined;
    return () => lord.nativeViews.unmount(handle);
  }, [id]);
  return h(View, { ref, style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, pointerEvents: 'none' } });
}

// The window's place in the overview, or null. WindowShell reads it.
export function useOverviewPlace(id) {
  return useStore(overview, (o) => o?.places.get(id) || null);
}

export function OverviewBackdrop() {
  const ref = useRef(null), [bound, setBound] = useState(false);
  useLayoutEffect(() => {
    if (!ref.current || !lord.nativeApps || !lord.windowList) return undefined;
    let token;
    try { const reply = nativeAppRequest(lord.nativeApps, { cmd: 'shellBackdrop', node: ref.current.id }); if (reply?.bound) token = reply.token; } catch (_) { /* old host */ }
    if (!token) return undefined;
    setBound(true);
    return () => { try { nativeAppRequest(lord.nativeApps, { cmd: 'shellBackdrop', unbind: token }); } catch (_) {} };
  }, []);
  return h(View, { ref, style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, pointerEvents: 'box-none' } }, bound ? null : h(BackdropFallback));
}

function BackdropFallback() {
  const o = useStore(overview);
  if (!o) return null;
  if (o.nativeBackdrop && lord.windowList) return h(NativeBackdrop);
  const { area } = o;
  return h(View, { onClick: closeOverview, style: { position: 'absolute', left: area.x, top: area.y, width: area.w, height: area.h,
    backgroundColor: 'rgba(8,10,16,0.45)', alignItems: 'center', justifyContent: 'center' } },
  (o.count ?? o.list.length) ? null : h(Text, { style: { fontSize: 15, color: '#fff' } }, t('shell.desktops.empty')));
}

// The anchor stays in the theme's stacking order; the session draws and updates its contents.
function NativeBackdrop() {
  const ref = useRef(null);
  useLayoutEffect(() => {
    const handle = ref.current ? lord.nativeViews.mount(ref.current.id, 'shell:overview-backdrop', JSON.stringify({ focused: true, args: {} }), lord.windowList) : 0;
    if (!handle) return undefined;
    const off = addRunner(handle, (effect) => {
      if (effect.kind === 'windowModel') applyNativeWindowState(effect.reply);
      else if (effect.kind === 'overviewState') overviewBridge.perform?.(effect);
      else if (effect.kind === 'snapAssistState') overviewBridge.assist?.(effect);
      else if (effect.kind === 'overview' && effect.op === 'backdrop') closeOverview();
    });
    globalThis.__lordNativeView();
    return () => { off(); lord.nativeViews.unmount(handle); };
  }, []);
  return h(View, { ref, style: { position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, pointerEvents: 'box-none' } });
}

// What the user chose in the chrome (native_view/overview.rs): the effects its view sends back.
function choose(effect) {
  switch (effect.op) {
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
function chromeArgs(o, all, active, th) {
  const windowsOf = Array.isArray(o.nativeChrome) ? o.nativeChrome.map((row) => {
    const w = row.icon && typeof row.title === 'string' ? null : wm.get(row.id);
    return (row.icon && typeof row.title === 'string') || w ? { ...row, title: row.title ?? windowTitle(w), icon: row.icon || windowIconFacts(w) } : null;
  }).filter(Boolean) : o.list.filter((w) => o.places.has(w.id)).map((w) => {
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
        const mine = Array.isArray(c.windows) ? c.windows.map((p) => ({ p, w: p.icon ? null : wm.get(p.id) })).filter(({ p, w }) => !!p.icon || !!w)
          : all.filter((w) => !w.minimized && !w.pip && !w.fullscreen && own(w) && onDesktopOf(w, c.id)).map((w) => ({ w, p: null }));
        return { id: c.id, x: c.x, y: c.y, w: c.w, h: c.h, name: t('shell.desktops.name', { n: index + 1 }), active: c.id === active,
          windows: mine.map(({ w, p }) => { if (p) return { x: p.x, y: p.y, w: p.w, h: p.h, icon: p.icon || windowIconFacts(w) };
            const r = wm.frame(w); return { x: (r.x - d.x) * k, y: (r.y - d.y) * k, w: Math.max(10, r.w * k), h: Math.max(8, r.h * k), icon: windowIconFacts(w) }; }) };
      }),
    };
  }
  return { windows: windowsOf, strip, assistToken: o.assist?.token };
}

// The chrome is a native view over the whole screen: it takes the pointer, so the windows under it
// (drawn smaller by WindowShell) need no handlers of their own.
const nativeOverviewReady = (o) => !!lord.windowList && o.nativeViewModel && (o.nativePlaces || !!o.assist) && Array.isArray(o.nativeChrome)
  && o.nativeChrome.every((row) => typeof row.title === 'string' && !!row.icon)
  && (!o.strip || o.strip.cards.every((card) => Array.isArray(card.windows) && card.windows.every((w) => !!w.icon)));

function NativeOverview({ o, th }) {
  const ref = useRef(null), state = useRef({ handle: 0, sent: '' });
  const version = useRef({ value: null, revision: 0 });
  const all = useStore(windows), active = useStore(activeDesktop);
  if (version.current.value !== o) { version.current.value = o; version.current.revision++; }
  const nativeModel = nativeOverviewReady(o);
  const s = settings.get();
  const nativeWallpaper = o.nativeViewTheme && !!th[nativeWallpaperCatalog] && th[nativeWallpaperCatalog] === th.wallpapers;
  const args = nativeModel ? { nativeModel: true, ...(!o.nativeViewLive ? { revision: version.current.revision, active } : null),
    ...(!o.nativeViewTheme ? { names: o.strip ? o.strip.cards.map((_, i) => t('shell.desktops.name', { n: i + 1 })) : [] } : null),
    ...(nativeWallpaper ? { nativeWallpaper: true } : { wallpaper: o.strip ? wallpaperThumb(findWallpaper(th.wallpapers, s.wallpaper, s.wallpaperUser)) : null }) }
    : chromeArgs(o, all, active, th);
  const json = JSON.stringify({ focused: true, args });
  useLayoutEffect(() => {
    const s = state.current;
    s.handle = ref.current ? (lord.windowList
      ? lord.nativeViews.mount(ref.current.id, 'shell:overview', json, lord.windowList)
      : lord.nativeViews.mount(ref.current.id, 'shell:overview', json)) : 0;
    s.sent = json;
    if (!s.handle) return undefined;
    const off = addRunner(s.handle, (effect) => {
      if (effect.kind === 'windowModel') applyNativeWindowState(effect.reply);
      else if (effect.kind === 'overviewState') overviewBridge.perform?.(effect);
      else if (effect.kind === 'snapAssistState') overviewBridge.assist?.(effect);
      else if (effect.kind === 'shellCloseWindow') wm.close(effect.id);
      else if (effect.kind === 'overview') { try { choose(effect); } catch (e) { console.error('overview:', e); } }
    });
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
  const [resident, setResident] = useState(false);
  const nativeCatalog = !!th[nativeWallpaperCatalog] && th[nativeWallpaperCatalog] === th.wallpapers;
  useLayoutEffect(() => {
    if (!nativeCatalog || !lord.windowList || !lord.nativeApps) { setResident(false); return undefined; }
    let token;
    try { const reply = nativeAppRequest(lord.nativeApps, { cmd: 'shellOverview' }); if (reply?.registered) token = reply.token; } catch (_) { /* old host */ }
    setResident(!!token);
    if (!token) return undefined;
    return () => { try { nativeAppRequest(lord.nativeApps, { cmd: 'shellOverview', unregister: token }); } catch (_) {} };
  }, [nativeCatalog]);
  if (!o) return null;
  if (resident && nativeCatalog && o.nativeViewTheme && o.nativeViewLive && nativeOverviewReady(o)) return null;
  return h(Layer, { name: 'overlay' }, h(NativeOverview, { o, th }));
}

setSnapAssistHook(openSnapAssist, true);
