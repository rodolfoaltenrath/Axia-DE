// osk.js — the on-screen keyboard's state (docs/ON-SCREEN-KEYBOARD.md). The panel is sdk/osk.jsx, the
// logic without a screen sdk/oskmodel.js.
//
// It opens only by hand: the status item, ❖⌃K, Settings, or the login screen's button. A text field
// taking focus never opens it. Once open, it keeps the field in view; the fields come from three places:
// this process (textfocus.js), a Linux app (zwp_text_input_v3, sdk/wayland.js) and an isolated app (a
// broker hint, sdk/privacy.js). A hint from an app is only obeyed for the window in front.
//
// The native panel queues keys in Rust; older hosts use lord.input.tap. Both use the same restricted
// path as a physical key. Nothing here keeps what is typed, offers suggestions or remembers
// keys; the panel is `protected`, so it is black in screenshots and recordings.
import { addListener, displayFor, mainDisplay, onCommit, screen, shellHasKeyboard } from '@lordos/runtime';
import { createStore } from './store.js';
import { settings } from './settings.js';
import { keyboard } from './keyboard.js';
import { wm, windows, workAreaOf, windowChrome, appIdOf, appMenus, windowModelFacts, applyNativeWindowState } from './windows.js';
import { shellLayers } from './layers.js';
import { onTextField, textFieldActive, textFieldCaret } from './textfocus.js';
import { avoidPlacement, fallbackLabels, keyboardTransition } from './oskmodel.js';

const CLOSED = { visible: false, dock: 'bottom', page: 0, shift: 0, box: null };
export const oskState = createStore({ ...CLOSED, hasKeyboard: true, labels: null });

const native = () => typeof lord !== 'undefined' && !!lord.input?.tap;
const hasKeyboard = () => (native() ? lord.input.hasKeyboard() : true);

let lifted = null;          // the window moved out of the way
let liftAsked = 0;          // the height it was asked for: an app with a minimum size may keep its own
let nativeLift;
let nativePlace, nativePlaceDisplays = false;
let replanTimer = 0;
let nativeReplan = null, nativeReplanPending = 0, nativeReplanSequence = 0, replanDeadline = 0;
let nativeCheck = null, checkSequence = 0;
const checks = new Map();

// Hosts predating the session-owned field service retain their former local hints.
let nativeFields, nativeFieldDisplays = false, legacyLinux = null, legacyApp = null;
function fieldRequest(input) {
  if (nativeFields === undefined) {
    try { const status=JSON.parse(lord.windowList.call('oskFieldsNative', JSON.stringify([{}, {cmd:'status'}])))?.result;
      nativeFields = status ? 2 : 0; nativeFieldDisplays=!!status?.residentDisplayFacts; }
    catch (_) {
      try { nativeFields = JSON.parse(lord.windowList.call('oskFields', JSON.stringify([{}, {cmd:'status'}])))?.result ? 1 : 0; }
      catch (_) { nativeFields = 0; }
    }
  }
  if (nativeFields === 2) {
    const call=(facts)=>JSON.parse(lord.windowList.call('oskFieldsNative', JSON.stringify([facts,input]))).result;
    let result=nativeFieldDisplays || !input.on ? call({}) : null;
    if (!result || result.needDisplayFacts) {
      const displays=(screen.displays || []).map(d=>({id:d.id,x:d.x,y:d.y,w:d.w,h:d.h,main:!!d.main,work:workAreaOf(d)}));
      result=call({displays});
    }
    return result;
  }
  if (input.cmd === 'linux' || input.cmd === 'app') {
    const focused=wm.focused(), id=input.cmd === 'linux' ? input.id : focused;
    input={...input, focused, focusedApp:input.cmd === 'app' && input.on ? appOfWindow(focused) : null, ...hintFor(id,input.y,input.h)};
  } else if (input.cmd === 'focus') input={...input, focused:wm.focused()};
  if (nativeFields === 1) return JSON.parse(lord.windowList.call('oskFields', JSON.stringify([{}, input]))).result;
  if (input.cmd === 'status') return { remote:legacyLinux || legacyApp };
  if (input.cmd === 'focus') {
    let cleared=0;
    if (legacyLinux && legacyLinux.id !== input.focused) { legacyLinux=null; cleared++; }
    if (legacyApp && legacyApp.id !== input.focused) { legacyApp=null; cleared++; }
    return { cleared };
  }
  const isLinux=input.cmd === 'linux', id=isLinux ? input.id : input.focused;
  if (isLinux ? id !== input.focused : input.on && (!id || input.app !== input.focusedApp)) return { ignored:true };
  const old=isLinux ? legacyLinux : legacyApp, moved=input.on && old?.id === id;
  const hint=input.on ? { id, y:input.y, h:input.h, fw:input.fw, fh:input.fh } : null;
  if (isLinux) legacyLinux=hint; else legacyApp=hint;
  return { ignored:false, moved };
}
const remoteField = () => fieldRequest({cmd:'status'}).remote;
const hintFor = (id, y, h) => {
  const w = wm.get(id), f = w ? wm.frame(w) : null;
  return { id, y, h, fw: f?.w, fh: f?.h };
};
// An isolated app is a Wayland window: its id is linux#<surface>, and args.appId says which app it is.
const appOfWindow = (id) => { const w = id ? wm.get(id) : null; return w?.args?.pkg ? w.args.appId : appIdOf(id); };

const refreshLabels = () => {
  let labels = null;
  try { labels = native() ? lord.input.keyLabels() : null; } catch (e) { /* server without it */ }
  oskState.set((s) => ({ ...s, labels: labels || fallbackLabels() }));
};

function windowLift(input) {
  if (nativeLift === undefined) {
    try { nativeLift=!!JSON.parse(lord.windowList.call('oskLiftNative', JSON.stringify([{}, {cmd:'state'}])))?.result; }
    catch (_) { nativeLift=false; }
  }
  if (!nativeLift) return null;
  const facts=input.cmd === 'apply' ? windowModelFacts() : {};
  const reply=JSON.parse(lord.windowList.call('oskLiftNative', JSON.stringify([facts,input])));
  if (reply.state) applyNativeWindowState(reply);
  return reply.result;
}
function dropLift() {
  if (windowLift({cmd:'drop'})) return;
  if (lifted) wm.dropFromKeyboard(lifted);
  lifted = null;
  liftAsked = 0;
}

// The window with the field, unless a shell surface (Search, a sheet) has the keyboard.
function fieldWindow() {
  if (!shellLayers() || shellHasKeyboard()) return null;
  const id = wm.focused();
  const w = id ? wm.get(id) : null;
  return w && !w.minimized ? w : null;
}

// From the window's top to its content: the title bar, and the theme's menu strip when it has one.
const contentTop = (w) => (w.args?.csd ? 0 : windowChrome().h + (appMenus.get()[w.id]?.length ? windowChrome().menu || 0 : 0));

function boxFor(w) {
  const d = w ? displayFor(wm.frame(w)) : mainDisplay();
  return { x: d.x, y: d.y, w: d.w, h: d.h };
}

function sessionPlacement() {
  if (nativePlace === undefined) {
    try { const caps=JSON.parse(lord.windowList.call('oskPlaceNative', JSON.stringify([{}, {cmd:'capabilities'}])))?.result;
      nativePlace=!!caps?.supported; nativePlaceDisplays=!!caps?.residentDisplayFacts; }
    catch (_) { nativePlace=false; }
  }
  if (!nativePlace) return null;
  const menus=appMenus.get(), menuWindows=Object.keys(menus).filter(id=>menus[id]?.length);
  const localActive=textFieldActive();
  const input={shellKeyboard:shellHasKeyboard(),localActive,caret:localActive ? textFieldCaret() : null,chrome:windowChrome(),menuWindows};
  const call=(facts)=>JSON.parse(lord.windowList.call('oskPlaceNative',JSON.stringify([facts,input])));
  let reply=nativePlaceDisplays ? call({}) : null;
  if (!reply || reply.result?.needDisplayFacts) {
    const displays=(screen.displays || []).map(d=>({id:d.id,x:d.x,y:d.y,w:d.w,h:d.h,main:!!d.main,work:workAreaOf(d)}));
    reply=call({displays});
  }
  if (reply.state) applyNativeWindowState(reply);
  return reply.result?.unsupported || reply.result?.needDisplayFacts ? null : reply.result;
}

// Keeps the field in view: the window moves or shrinks, or if there is no window the keyboard goes to
// the top of the display. The login screen moves its own column instead (themes/greeter).
function avoid() {
  if (!oskState.get().visible || !shellLayers()) return;
  const placement=sessionPlacement();
  if (placement) {
    if (placement.moved) scheduleCheck(400);
    if (oskState.get().visible) for (let i=0; i<placement.cleared; i++) scheduleCheck(40);
    const current=oskState.get(), box=placement.box;
    if (placement.dock !== current.dock || !current.box || ['x','y','w','h'].some(k=>current.box[k] !== box[k]))
      oskState.set((s)=>({ ...s, dock:placement.dock, box }));
    return;
  }
  const w = fieldWindow();
  const owned=windowLift({cmd:'reconcile',window:w?.id,localActive:textFieldActive()});
  if (!owned && lifted && lifted !== w?.id) dropLift();
  let r = remoteField();
  if (!owned && lifted && !r && !textFieldActive() && !String(lifted).startsWith('linux#')) { dropLift(); r = remoteField(); }
  const box = boxFor(w);
  const frame = w ? wm.frame(w) : null;
  const area = w ? workAreaOf(displayFor(frame)) : null;
  const plan = avoidPlacement({ box, frame, area, remote:r, caret:r ? null : textFieldCaret(),
    contentTop:r && w ? contentTop(w) : 0, fieldActive:textFieldActive() || !!r, windowId:w?.id,
    lifted:owned ? owned.window : lifted, liftAsked:owned ? owned.asked : liftAsked });
  if (plan.frame && w) {
    if (owned) {
      const result=windowLift({cmd:'apply',window:w.id,frame,desired:plan.frame});
      if (result.stale) replan(); else if (result.moved) scheduleCheck(400);
    } else {
      lifted = w.id; liftAsked = plan.frame.h;
      if (plan.frame.y !== frame.y || plan.frame.h !== frame.h) {
        wm.liftForKeyboard(w.id, plan.frame);
        scheduleCheck(400);                // did it take the size?
      }
    }
  }
  if (plan.dock !== oskState.get().dock || oskState.get().box?.x !== box.x) oskState.set((s) => ({ ...s, dock: plan.dock, box }));
}

// Each check keeps its own deadline, including while the native panel is replaced.
function scheduleCheckAt(deadline) {
  const token = ++checkSequence, delay = Math.max(1, deadline - lord.now());
  const check = { deadline, timer:0 };
  checks.set(token, check);
  if (!nativeCheck || !nativeCheck(token, delay)) check.timer = setTimeout(() => nativeChecked(token), delay);
}
function scheduleCheck(delay) { scheduleCheckAt(lord.now() + delay); }
function transferChecks() {
  const pending = [...checks.values()]; checks.clear();
  for (const check of pending) { clearTimeout(check.timer); scheduleCheckAt(check.deadline); }
}
export function registerNativeOskChecks(schedule) {
  nativeCheck = schedule; transferChecks();
  return () => { if (nativeCheck === schedule) { nativeCheck = null; transferChecks(); } };
}
function nativeChecked(token) {
  if (!checks.has(token)) return;
  checks.delete(token); avoid();
}

// The field may have moved: a row appeared above it, its window changed, the app gave a new place.
// avoid() decides again from where it is now, at most once in REPLAN_MS and only with the panel open.
const REPLAN_MS = 80;
function remainingReplan() { return Math.max(1, replanDeadline - lord.now()); }
function fallbackReplan() {
  replanTimer = setTimeout(() => { replanTimer = 0; replanDeadline = 0; avoid(); }, remainingReplan());
}
function scheduleNativeReplan() {
  if (!nativeReplan) return false;
  const token = ++nativeReplanSequence;
  if (!nativeReplan(token, remainingReplan())) return false;
  nativeReplanPending = token;
  return true;
}
function replan() {
  if (!oskState.get().visible || nativeReplanPending || replanTimer) return;
  replanDeadline = lord.now() + REPLAN_MS;
  if (!scheduleNativeReplan()) fallbackReplan();
}
// A pending check follows the newest mount. Tokens discard late effects from
// a replaced view; transfer preserves the deadline, including on unmount.
export function registerNativeOskReplan(schedule) {
  const pending = !!nativeReplanPending || !!replanTimer;
  nativeReplan = schedule;
  if (pending) {
    if (scheduleNativeReplan()) { clearTimeout(replanTimer); replanTimer = 0; }
    else {
      nativeReplanPending = 0;
      if (!replanTimer && oskState.get().visible) fallbackReplan();
    }
  }
  return () => {
    if (nativeReplan !== schedule) return;
    nativeReplan = null;
    if (nativeReplanPending && oskState.get().visible && !replanTimer) fallbackReplan();
    nativeReplanPending = 0;
  };
}
function nativeReplanned(token) {
  if (!token || token !== nativeReplanPending) return;
  nativeReplanPending = 0; replanDeadline = 0;
  avoid();
}

function show() {
  const w = fieldWindow();
  if (!oskState.get().visible) {
    refreshLabels();
    oskState.set((s) => ({ ...s, visible: true, page: 0, shift: 0, dock: 'bottom', box: boxFor(w) }));
  }
  scheduleCheck(40);                      // the caret is drawn after the render that gave the focus
}

function close() {
  dropLift();
  oskState.set((s) => ({ ...s, ...CLOSED }));
}

// Used after either the SDK or the native panel queues a tap.
function afterTap(scheduled = false, state = null) {
  const next = state || keyboardTransition(oskState.get(), 'key');
  if (next.shift !== oskState.get().shift) oskState.set((s) => ({ ...s, shift: next.shift }));
  if (!scheduled) setTimeout(avoid, 60);
}

// Open, it stays open until it's closed by hand; a field only moves it.
function fieldChanged() {
  if (oskState.get().visible) show();
}

export const osk = {
  available: native,
  show,
  hide: close,
  toggle() { if (oskState.get().visible) osk.hide(); else osk.show(); },
  setPage: (page) => oskState.set((s) => { const next = keyboardTransition(s, 'page', page); return { ...s, page: next.page, shift: next.shift }; }),
  setShift: (shift) => oskState.set((s) => ({ ...s, shift: keyboardTransition(s, 'setShift', shift).shift })),
  shift(lastShift, now) {
    const next = keyboardTransition({ ...oskState.get(), lastShift }, 'shift', undefined, now);
    oskState.set((s) => ({ ...s, page: next.page, shift: next.shift }));
    return next.lastShift;
  },
  // A key of the panel. Shift for one key lets go after it; a level comes from the layout.
  press(k) {
    if (!native()) return;
    lord.input.tap(k.code, k.level || 0);
    if (k.after) lord.input.tap(k.after, 0);
    afterTap();                           // the caret may have moved to another line
  },
  nativeTapped: afterTap,
  nativeState(state) { oskState.set((s) => s.shift === state.shift && s.page === state.page ? s : { ...s, shift:state.shift, page:state.page }); },
  reposition: avoid,
  nativeReplanned,
  nativeChecked,
  nextLayout() { keyboard.next(); setTimeout(refreshLabels, 0); },
  // Hints from elsewhere. id: the window; rect: field position in it, y < 0 when unknown.
  linuxField(id, on, y, h) {
    const result=fieldRequest({cmd:'linux', id, on, y, h});
    if (!result.ignored && !result.needDisplayFacts) { if (result.moved) replan(); else fieldChanged(); }
  },
  appField(app, on, y, h) {
    const result=fieldRequest({cmd:'app', app, on, y, h});
    if (!result.ignored && !result.needDisplayFacts) { if (result.moved) replan(); else fieldChanged(); }
  },
};

// Called by startShell and by the login screen.
export function startOsk() {
  if (!native()) return;
  oskState.set((s) => ({ ...s, hasKeyboard: hasKeyboard() }));
  refreshLabels();
  globalThis.__lordKeyboards = (present) => {
    oskState.set((s) => ({ ...s, hasKeyboard: !!present }));
  };
  onTextField(fieldChanged);
  onCommit(replan);                        // a commit is what moves a field
  settings.subscribe(() => { if (oskState.get().visible) setTimeout(refreshLabels, 0); });
  // the field's window changed: a focus hint belongs to the window that gave it
  windows.subscribe(() => {
    const {cleared}=fieldRequest({cmd:'focus'});
    for (let i=0; i<cleared; i++) fieldChanged();
  });
  // ❖⌃K: for whoever does have a keyboard and needs this one (a hand that can't hold keys, a pointer)
  addListener('keydown', (e) => {
    if (e.meta && e.ctrl && !e.alt && !e.repeat && String(e.base || e.key).toLowerCase() === 'k') osk.toggle();
  });
}
