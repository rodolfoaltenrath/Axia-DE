// diskwatch.js — session notices when a disk gets too hot or its SMART health gets worse
// (docs/MONITOR.md, "Disk temperature and health"). startShell calls startDiskWatch().
//
// Temperature sampling and notifications are owned by the resident Rust session service.
// Health: the Rust session schedules reads, persists health and delivers alerts. This adapter
// still obtains cached summaries through smart.refresh and sends the results back to the session.
// Both are off with settings.monitor.diskAlerts = false (the switch in Monitor → Disks).
import { notify } from './notify.js';
import { t } from './i18n.js';
import { smart, diskAlertPrefs } from './smart.js';
import { disks, needsDiskFormats, openDiskFormats } from './disks.js';
import { notificationBridge } from './nativenotifications.js';
import { diskHealthBridge } from './nativediskhealth.js';

let started = false;

async function checkHealth() {
  if (!diskAlertPrefs()) return;
  let list = [];
  try { list = lord.disks.list() || []; } catch (e) { return; }
  let temps = null;
  try { temps = lord.monitor.diskTemps(); } catch (e) { /* none yet */ }
  const awake = new Set((temps?.disks || []).filter((d) => d.awake).map((d) => d.name));
  for (const d of list) {
    if (!smart.smartable(d.name) || d.transport === 'loop') continue;
    const s = await smart.refresh(d, { awake: awake.has(d.name) });
    if (!s) continue;
    const reply = lord.nativeApps.request(JSON.stringify({cmd:'diskHealthResult',disk:d,summary:s}));
    for (const effect of reply?.effects || []) notificationBridge.perform?.(effect);
  }
}
diskHealthBridge.perform = () => { checkHealth().catch(e => console.error('disk health:', e)); };

// A disk plugged in with a format that needs Disk Formats: one offer per volume while this session lasts.
const offered = new Set();
function volumesOf() {
  const out = [];
  try { for (const d of lord.disks.list() || []) if (!d.system) out.push(d, ...(d.partitions || d.children || [])); } catch (e) { /* none */ }
  return out.filter((v) => v.fstype && !v.mountpoint);
}
function offerFormats(first) {
  for (const v of volumesOf()) {
    const key = v.uuid || v.name;
    if (offered.has(key) || !needsDiskFormats(v.fstype)) continue;
    offered.add(key);
    if (first) continue;                  // what was already here at login isn't news
    notify({ app: 'store', title: t('files.disk.formatsTitle', { name: v.label || v.name }), body: t('files.disk.formatsDetail'),
      actions: [{ id: 'store', label: t('files.disk.formatsGet'), run: openDiskFormats }] });
  }
}

export function startDiskWatch() {
  if (started || typeof lord === 'undefined' || !lord.monitor?.watchDisks || !lord.disks || typeof lord.greeter !== 'undefined') return;
  started = true;
  offerFormats(true);
  disks.watch(() => offerFormats(false));
}
