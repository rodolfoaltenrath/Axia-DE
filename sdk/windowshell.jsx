// windowshell.jsx — <WindowShell>: a window's node with invisible borders for resizing
// on all 4 sides and 4 corners, 6 px outside the frame and 3 px inside, with the
// cursor for each direction. Moving and resizing is done by axia-server in C (wm.beginMove/beginResize,
// docs/WINDOWS.md): the theme doesn't receive an event per frame.
//
//   <WindowShell win={w} style={{ borderRadius: 12, backgroundColor, overflow: 'hidden', boxShadow }}
//                onMouseDown={() => wm.focus(w.id)}>
//     <View onMouseDown={(e) => wm.beginMove(w.id)}>…title bar…</View>
//     <AppHost id={w.id} focused={focused} />
//   </WindowShell>
//
// A window of a hidden desktop that is still mounted (a LordOS app, useWindows mounted) stays here with
// display: none, so it keeps its state; in the overview the window takes its place in the grid.
import { createElement as h, useLayoutEffect, useRef } from 'react';
import { View } from '@lordos/runtime';
import { useStore } from './store.js';
import { wm, fxNodes, windowViews, nativeFrameGeometry } from './windows.js';
import { OverviewPlaceholder, useOverviewPlace } from './overview.jsx';
import { useTheme, nativeShellPalette } from './theme.js';
import { nativeWallpaperCatalog } from './wallpapers.js';

export const WINDOW_EDGE = 6;     // px of border outside the frame
const INSIDE = 3;                 // and inside
const CORNER = 16;

// Shared by both themes, including clients that draw their own decorations.
const MAXIMIZED_CORNERS = {
  borderRadius: 0, borderTopLeftRadius: 0, borderTopRightRadius: 0,
  borderBottomLeftRadius: 12, borderBottomRightRadius: 12, overflow: 'hidden',
};

// [xdg edges, cursor, style]
const GRIPS = [
  [1, 'ns-resize', (t) => ({ left: CORNER, right: CORNER, top: 0, height: t })],
  [2, 'ns-resize', (t) => ({ left: CORNER, right: CORNER, bottom: 0, height: t })],
  [4, 'ew-resize', (t) => ({ top: CORNER, bottom: CORNER, left: 0, width: t })],
  [8, 'ew-resize', (t) => ({ top: CORNER, bottom: CORNER, right: 0, width: t })],
  [5, 'nwse-resize', () => ({ left: 0, top: 0, width: CORNER, height: CORNER })],
  [10, 'nwse-resize', () => ({ right: 0, bottom: 0, width: CORNER, height: CORNER })],
  [9, 'nesw-resize', () => ({ right: 0, top: 0, width: CORNER, height: CORNER })],
  [6, 'nesw-resize', () => ({ left: 0, bottom: 0, width: CORNER, height: CORNER })],
];

// frame: { own, transparent } — how the theme frames this window; the session then paints its border, radius,
// shadow and background on the node (window_frame.rs) and `frameStyle` is only the fallback for a host
// without a session (the app host). Without `frame` (a third-party theme) `style` is all of it, as before.
// leaving: the theme's minimize effect is drawing the window on its way out.
const APP_HOST = typeof __AXIA_APP_HOST__ !== 'undefined' && __AXIA_APP_HOST__;
const planOf = (frame) => 4 | (frame.own ? 1 : 0) | (frame.transparent ? 2 : 0);

export function WindowShell({ win, style, frame = null, frameStyle = null, children, onMouseDown, resizable = true, leaving = false }) {
  const th = useTheme(), palette = th[nativeShellPalette];
  const nativePlaceholder = !!th.wallpapers && th[nativeWallpaperCatalog] === th.wallpapers
    && !!palette && palette.windowBg === th.windowBg && palette.textDim === th.textDim;
  const geo = wm.frame(win);
  const tv = useOverviewPlace(win.id);
  const painted = frame && !APP_HOST;
  const nativeVisibility = !!painted && !!lord.windowList?.frameVisibility?.();
  const nativeGrips = !!painted && !!lord.windowList?.frameGrips?.();
  const nativeOverviewInput = !!painted && !!lord.windowList?.frameOverviewInput?.();
  const geometryReady = useStore(nativeFrameGeometry);
  const hasOffsets = style && ['left','top','right','bottom'].some((key) => Object.prototype.hasOwnProperty.call(style,key));
  const nativeGeometry = !!painted && geometryReady && !hasOffsets;
  const here = useStore(windowViews, (v) => nativeVisibility || !v.sets.parked.has(win.id));
  const m = resizable && !win.maximized && !tv ? WINDOW_EDGE : 0;
  const inner = useRef(null), binding = useRef({ node: 0, plan: 0 });
  const plan = useRef(0);
  plan.current = frame ? planOf(frame) | (nativePlaceholder ? 8 : 0) | (nativeVisibility ? 16 : 0) | (leaving ? 32 : 0) | (nativeGrips && resizable ? 64 : 0) | (nativeOverviewInput ? 128 : 0) | (nativeGeometry ? 256 : 0) | (resizable ? 512 : 0) : 0;
  const currentPlan = plan.current;
  if (!inner.current) inner.current = (n) => {
    binding.current.node = n?.id || 0;
    if (APP_HOST) {
      if (n && n.id) fxNodes.set(win.id, n.id); else fxNodes.delete(win.id);
    } else { lord.windowList.bindFx(win.id, n?.id || 0, plan.current); binding.current.plan = plan.current; }
  };
  useLayoutEffect(() => {
    const b = binding.current;
    if (!APP_HOST && b.node && b.plan !== currentPlan) { lord.windowList.bindFx(win.id, b.node, currentPlan); b.plan = currentPlan; }
  }, [win.id, currentPlan]);
  const place = tv ? { transform: `translate(${tv.x - geo.x}px, ${tv.y - geo.y}px) scale(${tv.scale})`, transformOrigin: 'left top' } : null;
  return (
    <View ref={wm.frameRef(win.id, m)} onMouseDown={tv ? undefined : onMouseDown}
      style={{ position: 'absolute', ...(nativeGeometry ? null : { left: geo.x - m, top: geo.y - m, width: geo.w + 2 * m, height: geo.h + 2 * m }), ...(nativeVisibility ? null : { display: here && (!win.minimized || tv || leaving) ? 'flex' : 'none' }), ...(!nativeOverviewInput && tv ? { pointerEvents: 'box-none' } : null) }}>
      <View ref={inner.current} style={{ position: 'absolute', ...(nativeGeometry ? null : { left: m, top: m, right: m, bottom: m }), ...(painted ? null : frameStyle), ...style, ...(!painted && win.maximized && !win.fullscreen ? MAXIMIZED_CORNERS : null), ...(painted ? null : place) }}>
        {tv ? h(OverviewPlaceholder, { win, scale: tv.scale, resident: !!painted && nativePlaceholder }) : null}
        {children}
      </View>
      {!nativeGrips && m > 0 && GRIPS.map(([edges, cursor, at]) => (
        <View key={edges} style={{ position: 'absolute', cursor, ...at(m + INSIDE) }}
          onMouseDown={(e) => { e.stopPropagation(); wm.focus(win.id); wm.beginResize(win.id, edges); }} />
      ))}
    </View>
  );
}
