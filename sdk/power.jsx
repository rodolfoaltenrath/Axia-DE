// power.jsx — Restart… and Shut Down… from the session (0.8.1; docs/SESSIONS.md, "Restart and Shut
// Down from a session").
//
// session.restart() / session.shutdown() open <PowerDialog>, which a theme renders in the «modal»
// layer. The sheet is a native view (rust/axia-shell/src/power_dialog.rs): its countdown, keys,
// states and captions are Rust's. This is what needs the shell: saving the session, asking logind
// through the Rust service and C D-Bus adapter, and passing its answer back. The host decides
// authorization, including other sessions and apps preventing shutdown.
import { createElement as h, useRef, useState } from 'react';
import { mainDisplay, screen } from '@lordos/runtime';
import { createStore, useStore } from './store.js';
import { windows } from './windows.js';
import { windowAppName } from './apps.js';
import { flushSession, resumeSession } from './sessionrestore.jsx';
import { onSessionPowerResult } from './hardware.jsx';
import { NativeView } from './nativeview.js';

const MANIFEST = { id: 'shell:power', shell: true, appearanceSource: 'native', keyboard: true, fullTheme: true };

// null, or the sheet that is up: { action, id }
export const powerAsk = createStore(null);
let sequence = 0, sent = false;
const sheet = { current: 0 };                    // the mounted view

// A local Fedora seat, or the monitor connection of the original session daemon.
export const canPower = () => typeof lord.session?.power === 'function'
  && typeof lord.session.hostPower === 'function' && lord.session.hostPower();

export function askPower(action) {
  if (action !== 'reboot' && action !== 'poweroff') return;
  if (!sent) powerAsk.set({ action, id: ++sequence });
}

const tell = (cmd, extra = {}) => {
  if (!sheet.current) return;
  lord.nativeViews.action(sheet.current, { action: [cmd], extra });
  globalThis.__lordNativeView?.();
};

onSessionPowerResult((data) => { if (data?.ok === false) tell('refused', { why: String(data.why || '') }); });

function onEffect(effect) {
  switch (effect.kind) {
    case 'powerSend': {
      flushSession();                              // what is open, before anything starts closing
      sent = !!(canPower() && lord.session.power(effect.action));
      // answered from a later task: the view is still handing out its effects
      const ok = sent;
      if (!ok) resumeSession();
      setTimeout(() => tell('sent', { ok }), 0);
      return true;
    }
    case 'powerRefused': if (sent) { sent = false; resumeSession(); } return true;
    case 'powerClose': setTimeout(() => powerAsk.set(null), 0); return true;
    default: return false;
  }
}

// What the sheet is told once: the apps still open and where the main display is.
function Sheet({ action }) {
  const [args] = useState(() => {
    const names = [];
    for (const w of windows.get()) { const name = windowAppName(w); if (name && !names.includes(name)) names.push(name); }
    const display = mainDisplay();
    return { action, apps: names, display: { x: display.x, y: display.y, w: display.w, h: display.h } };
  });
  const handle = useRef(sheet).current;
  return h(NativeView, { manifest: MANIFEST, args, handleRef: handle, onEffect,
    style: { position: 'absolute', left: 0, top: 0, width: screen.width, height: screen.height } });
}

export function PowerDialog() {
  const ask = useStore(powerAsk);
  return ask ? h(Sheet, { key: ask.id, action: ask.action }) : null;
}
