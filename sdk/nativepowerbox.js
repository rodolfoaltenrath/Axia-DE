// Compatibility signal while the chooser's mount is still owned by React.
import { createStore } from './store.js';

export const visiblePowerbox = createStore(null);
export function powerboxRequest(cmd, fields = {}) {
  const reply = lord.launcher.request(JSON.stringify({ op: 'powerbox', cmd, ...fields }));
  if (reply?.error) throw new Error(`file chooser: ${reply.error}`);
  visiblePowerbox.set(() => reply.head);
  return reply;
}
export function refreshPowerbox() {
  if (!lord.launcher?.request) return;
  const reply = lord.launcher.request('{"op":"powerbox","cmd":"drain"}');
  if (reply?.changed) visiblePowerbox.set(() => reply.head);
}
