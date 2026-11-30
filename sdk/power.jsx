// Intent/transport adapter. Rust owns the confirmation, identity, keyboard,
// countdown, animation and native scene host.
import { flushSession, resumeSession } from './sessionrestore.jsx';
import { onSessionPowerResult } from './hardware.jsx';
import { nativeAppRequest } from './nativeappmodel.js';
import { syncNativeCatalog } from './nativecatalog.js';
import { powerBridge } from './nativepower.js';
import './nativeview.js';

const command = (action, extra = {}) => nativeAppRequest(lord.nativeApps, { cmd: 'powerCommand', action, ...extra });
export const canPower = () => typeof lord.session?.power === 'function'
  && typeof lord.session.hostPower === 'function' && lord.session.hostPower();
export function askPower(action) {
  syncNativeCatalog();
  command('ask', { power: action });
  globalThis.__lordNativeView?.();
}

// Correlation for the asynchronous transport, never confirmation policy.
let pendingRequest = null;
const result = (nonce, ok, why = 'unavailable') => {
  const reply = command('result', { nonce, ok, why });
  if (reply.resume) resumeSession();
};
onSessionPowerResult(data => {
  if (data?.ok !== false || pendingRequest === null) return;
  const nonce = pendingRequest;pendingRequest = null;
  result(nonce, false, String(data.why || ''));
});
powerBridge.perform = effect => {
  const claim = command('claim', { nonce: effect.nonce });
  if (!claim.allowed) return;
  flushSession();
  pendingRequest = effect.nonce;
  let ok = false;
  try { ok = !!(canPower() && lord.session.power(claim.action)); } catch (_) {}
  if (!ok) pendingRequest = null;
  result(effect.nonce, ok);
};

// Read-only compatibility for older callers. No React mount or mirrored store.
export const powerAsk = { get: () => { const state = command('status');return state.opened ? { id: state.nonce, action: state.action } : null; } };
export const PowerDialog = () => null;
