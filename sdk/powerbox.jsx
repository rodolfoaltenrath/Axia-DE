// Broker permissions/descriptor transport. All picker UI/state belongs to Rust.
import { createElement as h, Component } from 'react';
import { createStore, useStore } from './store.js';
import { useLocale, appName } from './i18n.js';
import { getApp } from './windows.js';
import { RustFileDialog } from './rustfiles.js';
import { filesRequest } from './fileshost.js';
// The store only signals a new visible item; Rust owns the queue and completion rules.
const visible = createStore(null);
function chooser(cmd, fields = {}) {
  const reply = lord.launcher.request(JSON.stringify({ op: 'powerbox', cmd, ...fields }));
  if (reply?.error) throw new Error(`file chooser: ${reply.error}`);
  visible.set(() => reply.head);
  return reply;
}
globalThis.__lordBrokerPick = (reqid, app, save, suggest) => {
  chooser('enqueue', { item: { reqid, app, save: !!save, suggest: suggest || '' } });
};
globalThis.__axiaPortalPick = (request) => {
  const native = filesRequest({ op: 'externalPrepare', ...request });
  chooser('enqueue', { item: { external: true, request, native } });
};
globalThis.__axiaPortalClose = (id) => chooser('closePortal', { id });
function finish(item, path) {
  item = chooser('finish', { key: item.key }).item;
  if (!item) return;
  if (item.external) {
    const paths = path ? (Array.isArray(path) ? path : [path]) : [];
    try {
      const { uris } = filesRequest({ op: 'externalUris', paths, save: item.request.mode === 'save', files: item.native.files });
      lord.portal.pickResult(item.request.id, uris);
    } catch (error) {
      lord.portal.pickResult(item.request.id, []);
      console.log(`File chooser: ${error.message}`);
    }
  } else lord.broker.pickResult(item.reqid, path || '');
}
// A dialog that breaks while drawing is answered as cancelled: the application that asked must
// never be left waiting, and the next request must still be able to open.
class DialogGuard extends Component {
  constructor(props) { super(props); this.state = { failed: false }; }
  static getDerivedStateFromError() { return { failed: true }; }
  componentDidCatch(error) { console.log(`File chooser: the dialog failed: ${error?.message || error}`); this.props.onFail(); }
  render() { return this.state.failed ? null : this.props.children; }
}
export function Powerbox() {
  const item = useStore(visible);
  const { t } = useLocale();
  if (!item) return null;
  const answer = { onPick: (path) => finish(item, path), onClose: () => finish(item, '') };
  // only the pattern's text goes on to Rust, which built it: no JavaScript RegExp in between
  const dialog = item.external
    ? h(RustFileDialog, { ...item.native, filter: item.native.filter ? { source: item.native.filter } : null, ...answer })
    : h(RustFileDialog, { mode: item.save ? 'save' : 'open', name: item.suggest,
      title: t(item.save ? 'powerbox.saveTitle' : 'powerbox.openTitle', { app: appName(getApp(item.app)) || item.app }), ...answer });
  return h(DialogGuard, { key: item.key, onFail: () => finish(item, '') }, dialog);
}
const inApp = () => typeof lord !== 'undefined' && lord.broker && typeof lord.broker.pick === 'function';
export async function openFile() {
  if (!inApp()) throw new Error('the file dialog only exists in an isolated app');
  const r = lord.broker.pick(false, '');
  if (!r) return null;
  try { const data = lord.broker.fdRead(r.fd); return { name: r.name, arrayBuffer: () => data, text: () => new TextDecoder().decode(data) }; }
  finally { lord.broker.fdClose(r.fd); }
}
export async function saveFile(suggestedName, data) {
  if (!inApp()) throw new Error('the file dialog only exists in an isolated app');
  const r = lord.broker.pick(true, suggestedName || 'arquivo.txt');
  if (!r) return false;
  try { const buf = typeof data === 'string' ? new TextEncoder().encode(data).buffer : data; return { name: r.name, ok: lord.broker.fdWrite(r.fd, buf) }; }
  finally { lord.broker.fdClose(r.fd); }
}
