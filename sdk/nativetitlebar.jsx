// A window's title bar drawn by the Rust native view host (native_view/titlebar.rs).
// The shell always mounts this header for framed windows. Lean on purpose:
// it only mounts the view, sends identity/geometry, and hands the
// native state replies to the compatibility mirror and remaining effects to the theme.
import { createElement as h, useEffect, useLayoutEffect, useRef } from 'react';
import { View } from '@lordos/runtime';
import { addRunner } from './nativeview.js';
import { applyNativeWindowState } from './windows.js';

// Rust reads the palette and controls natively. onDrag(x, y): screen coordinates.
export function NativeTitleBar({ id, fallbackTitle, height, onDrag, onFallback, onMax, onAct }) {
  const ref = useRef(null), state = useRef({ handle: 0, sent: '' }), calls = useRef(null);
  calls.current = { onDrag, onFallback, onMax, onAct };
  const json = JSON.stringify({ focused: true, args: { id, fallbackTitle, height } });
  useLayoutEffect(() => {
    const s = state.current;
    s.handle = ref.current ? lord.nativeViews.mount(ref.current.id, 'shell:titlebar', json, lord.windowList) : 0;
    s.sent = json;
    if (!s.handle) return undefined;
    const off = addRunner(s.handle, (effect) => {
      const c = calls.current;
      try {
        if (effect.kind === 'winDrag') {
          const [ox, oy] = lord.getLayout(ref.current.id), x = ox + (effect.x || 0), y = oy + (effect.y || 0);
          const started = c.onDrag(x, y);
          if (c.onFallback && !started) {
            if (typeof lord.windowList?.frameFallbackMove === 'function' && typeof lord.nativeViews?.action === 'function') {
              try { lord.nativeViews.action(s.handle, { action:['fallbackDrag'], extra:{ screenX:x, screenY:y } }); }
              catch (_) { c.onFallback(x, y); }
            } else c.onFallback(x, y);
          }
        }
        else if (effect.kind === 'winFallback' && !effect.ok) c.onFallback?.(effect.x, effect.y, effect.dx, effect.dy, effect.currentX, effect.currentY);
        else if (effect.kind === 'windowModel') applyNativeWindowState(effect.reply);
        else if (effect.kind === 'winMax') c.onMax();
        else if (effect.kind === 'winAct') c.onAct(effect.key);
      } catch (e) { console.error('title bar:', e); }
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
  return h(View, { ref, style: { height } });
}
