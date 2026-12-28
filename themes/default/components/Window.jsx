// Window frame: draggable title bar, traffic lights, shadow. The content is the app
// (the SDK's AppHost); the theme only decides how the frame looks. Moving and resizing (invisible
// borders on all 4 sides and 4 corners, <WindowShell>) is done by axia-server in C
// (docs/WINDOWS.md), a maximized or snapped window coming loose at its own size as soon as it moves;
// the JS drag below is only a fallback for when the C one can't start.
import { View, addListener, wm, AppHost, appName, WindowShell, solidOver, appAppearance, NativeTitleBar } from '@lordos/sdk';
import { useLayoutEffect, useRef } from 'react';
import { NativeWindowMenu } from '../../../sdk/nativewindowmenu.js';

const TITLE_H = 40;
const LIGHTS = [
  { key: 'close', act: (id) => wm.close(id) },
  { key: 'min', act: (id) => wm.minimize(id) },
  { key: 'max', act: (id) => wm.toggleMaximize(id) },
];

// leaving: the minimize effect is drawing it on its way to the Dock (natively, see index.jsx).

export function Window({ win, app, t, focused, leaving = false }) {
  const stopDrag = useRef(null);
  const mounted = useRef(false);
  const shared = appAppearance(t);
  const plan = win.app === 'files' && win.args?.nativeChrome ? win.args.nativeChrome : shared.chrome;
  const chrome = plan?.schema === 1 && Array.isArray(plan.buttons) ? plan : null;
  t = chrome ? { ...t, ...chrome.tokens } : t;
  const geo = wm.frame(win);
  const fxs = leaving ? { pointerEvents: 'none' } : null;

  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; stopDrag.current?.(); stopDrag.current = null; };
  }, [win.id]);
  const fallback = (x, y, dx, dy, currentX, currentY) => {
    if (!mounted.current) return;
    stopDrag.current?.();
    const offset = { dx: Number.isFinite(dx) ? dx : x - geo.x, dy: Number.isFinite(dy) ? dy : y - geo.y };
    const offMove = addListener('pointermove', (e) => wm.move(win.id, e.x - offset.dx, e.y - offset.dy));
    const offUp = addListener('pointerup', () => { stopDrag.current?.(); stopDrag.current = null; });
    stopDrag.current = () => { offMove(); offUp(); };
    if (Number.isFinite(currentX) && Number.isFinite(currentY)) wm.move(win.id, currentX - offset.dx, currentY - offset.dy);
  };

  // Linux app that draws its own frame (GTK, Chromium and Firefox with their own bar): only the
  // content, with the theme's shadow (the session paints it, window_frame.rs; the style here is the app
  // host's fallback). A right click on its bar asks for the window menu
  // (w.windowMenu): the same items as the menu bar's Window menu.
  if (win.args?.csd || app.ownFrame) {
    const wmenu = win.windowMenu;
    return (
      <WindowShell win={win} leaving={leaving} onMouseDown={() => wm.focus(win.id)} style={fxs}
        frame={{ own: !!app.ownFrame, transparent: !!app.transparent }}
        frameStyle={{ ...(app.ownFrame ? { borderRadius: win.maximized ? 0 : 12, overflow: 'hidden' } : null), boxShadow: focused ? '0 24px 56px rgba(0,0,0,0.5)' : '0 10px 28px rgba(0,0,0,0.3)' }}>
        <AppHost id={win.id} focused={focused} />
        {wmenu && <NativeWindowMenu id={win.id} />}
      </WindowShell>
    );
  }

  return (
    <WindowShell win={win} leaving={leaving} onMouseDown={() => wm.focus(win.id)} style={fxs}
    frame={{ own: !!app.ownFrame, transparent: !!app.transparent }} frameStyle={{
      borderRadius: win.maximized ? 0 : chrome?.radius ?? 12, backgroundColor: app.transparent ? 'transparent' : t.windowBg, overflow: 'hidden',
      // a transparent app (the Terminal) has nothing behind its border: the border is drawn opaque
      border: `1px solid ${app.transparent ? solidOver(t.windowBorder, t.titleBg) : t.windowBorder}`,
      boxShadow: focused ? chrome?.shadowFocused || '0 24px 56px rgba(0,0,0,0.55)' : chrome?.shadowInactive || '0 10px 28px rgba(0,0,0,0.32)',
    }}>
      <NativeTitleBar id={win.id} fallbackTitle={appName(app) || ''} height={TITLE_H}
        onDrag={() => wm.beginMove(win.id)} onFallback={fallback}
        onMax={() => wm.toggleMaximize(win.id)} onAct={(key) => LIGHTS.find((c) => c.key === key)?.act(win.id)} />
      <View style={{ height: 1, backgroundColor: app.transparent ? solidOver(t.separator, t.titleBg) : t.separator }} />
      <View style={{ flex: 1 }}><AppHost id={win.id} focused={focused} /></View>
    </WindowShell>
  );
}
