// print.js — printing and printers (CUPS over IPP from our own C client, lord.print) and
// network eSCL scanners. See docs/PRINTING.md.
//
// For apps:
//   print.open({ title, path })            print a PDF (opens the system dialog)
//   print.open({ title, doc })             a PDF already opened with pdf.open (with its annotations)
//   print.open({ title, text, mono })      text (Editor, Notes): a PDF is built in axia-doc
//   print.open({ title, image })           an image (Photos, the scanner)
//     → promise: { job, printer } | { saved: path } | null (cancelled)
//
// What follows is used by Settings → Printers and the Scanner:
//   printers() → { printers: [{ name, info, location, model, state, message, accepting, color, media, sides, colorModes }], default }
//   jobs(), cancel(id), add(name, uri, info, location), remove(name), setDefault(name)
//   discover() → { printers: [{ name, uri, addr, port, model, uuid, color, duplex }], scanners: [{ name, addr, port, rs, model }] }
//   scanCaps(scanner), scan(scanner, settings) → { file, format, bytes }
//   submit(printer, blob | pdfPath, options) → { job }
import { createStore } from './store.js';
import { tOptional } from './i18n.js';
import { errorText } from './errors.js';
import { printBridge } from './nativeprint.js';

// lord.print reports short codes ('no-cups', 'unreachable'…): the message is their translation (print.err.*).
const printError = (code, detail) => Object.assign(new Error(code ? tOptional(`print.err.${code}`, { detail: detail || '' }) ?? errorText(code) : errorText('sys.unknown')), { code, detail });
export const nativePrintError = (code, detail, client) => client ? errorText(code) : printError(code, detail).message;

const has = () => typeof lord !== 'undefined' && typeof lord.print !== 'undefined';
const waiting = new Map();
let timer = null;
const eventDriven = () => has() && lord.print.eventDriven === true;

function pump() {
  let evs = null;
  try { evs = lord.print.poll(); } catch (e) { evs = null; }
  for (const e of evs || []) {
    const w = waiting.get(e.id);
    if (!w) continue;
    waiting.delete(e.id);
    if (e.ok) w.resolve(e.data);
    else w.reject(printError(e.data?.error, e.data?.detail));
  }
  if (!waiting.size && timer) { clearInterval(timer); timer = null; }
}
globalThis.__lordPrintReady = () => { if (has()) pump(); };

function wait(id) {
  if (!(id > 0)) return Promise.reject(printError('busy'));
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    if (!timer && !eventDriven()) timer = setInterval(pump, 50);
  });
}

const call = (fn) => { try { return wait(fn()); } catch (e) { return Promise.reject(e); } };

// Compatibility dialog for hosts that do not offer the session-owned modal.
export const printRequest = createStore(null);    // { source, resolve }
const nativeRequests = new Map();
printBridge.perform = effect => {
  const resolve = nativeRequests.get(effect.key);
  if (!resolve) return;
  nativeRequests.delete(effect.key);
  resolve(effect.result);
};
function nativeSource(source) {
  if (!source || typeof source !== 'object' || (source.title != null && typeof source.title !== 'string')) return null;
  const title=source.title || '';
  if (source.text != null) return typeof source.text === 'string' ? {text:source.text,title,mono:!!source.mono} : null;
  if (source.image) return typeof source.image === 'string' ? {image:source.image,title} : null;
  if (source.doc) return Number.isInteger(source.doc.sid) && source.doc.sid>0 && source.doc.sid<=2147483647 ? {sid:source.doc.sid,title} : null;
  return typeof source.path === 'string' && source.path ? {path:source.path,title} : null;
}

export const print = {
  available: () => has(),
  hasCups: () => has() && lord.print.hasCups(),
  printers: () => call(() => lord.print.printers()),
  jobs: () => call(() => lord.print.jobs()),
  cancel: (id) => call(() => lord.print.cancel(id)),
  add: (name, uri, info = '', location = '') => call(() => lord.print.add(name, uri, info, location)),
  remove: (name) => call(() => lord.print.remove(name)),
  setDefault: (name) => call(() => lord.print.setDefault(name)),
  discover: () => call(() => lord.print.discover()),
  scanCaps: (s) => call(() => lord.print.scanCaps(s.addr, s.port, s.rs || 'eSCL')),
  scan: (s, settings) => call(() => lord.print.scan(s.addr, s.port, s.rs || 'eSCL', JSON.stringify(settings))),
  submit: (printer, source, options = {}) => call(() => lord.print.submit(printer, source, JSON.stringify(options))),
  // Opens the dialog. If one is already open, the new one waits its turn (returns null).
  open(source) {
    if (printRequest.get() || nativeRequests.size) return Promise.resolve(null);
    const input=nativeSource(source);
    if (input && !(typeof __AXIA_APP_HOST__ !== 'undefined' && __AXIA_APP_HOST__)) {
      try {
        const reply=lord.nativeApps?.request(JSON.stringify({cmd:'shellPrint',action:'open',source:input}));
        if (reply?.busy) return Promise.resolve(null);
        if (reply?.opened && Number.isSafeInteger(reply.key) && reply.key>0)
          return new Promise(resolve => { nativeRequests.set(reply.key,resolve); try { globalThis.__lordNativeView?.(); } catch (_) {} });
      } catch (_) { /* A previous session host keeps the React dialog. */ }
    }
    return new Promise((resolve) => printRequest.set({ source, resolve }));
  },
};

// CUPS name from a free-form name: "Office (HP)" → "Office_HP"
export const queueName = (s) => String(s).normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^A-Za-z0-9_-]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 60) || 'Impresora';
