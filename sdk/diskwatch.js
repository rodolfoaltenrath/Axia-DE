// diskwatch.js — session notices when a disk gets too hot or its SMART health gets worse
// (docs/MONITOR.md, "Disk temperature and health"). startShell calls startDiskWatch().
//
// Temperatures: the resident Rust service reads Monitor samples and decides when to alert; this
// compatibility adapter renders the notification and its action.
// Health: every 6 hours (the first 3 minutes after login) the cached summary of each disk is
// refreshed (smart.refresh: smart-health, which never wakes a resting disk). A notice only when a
// disk is worse than the last time it was noticed (settings.monitor.diskHealth, by model and serial).
// Both are off with settings.monitor.diskAlerts = false (the switch in Monitor → Disks).
import { settings } from './settings.js';
import { notify } from './notify.js';
import { t } from './i18n.js';
import { wm } from './windows.js';
import { smart, diskAlertPrefs } from './smart.js';
import { disks, needsDiskFormats, openDiskFormats } from './disks.js';
import { HEALTH_RANK } from './smartparse.js';
import { diskWatchBridge } from './nativediskwatch.js';

const HEALTH_EVERY = 6 * 3600 * 1000, HEALTH_FIRST = 3 * 60 * 1000;
let started = false;

const label = (d) => d.model || `/dev/${d.name}`;

diskWatchBridge.perform = ({alerts}) => {
  for (const {disk: d, max, critical} of alerts || []) {
    notify({
      app: 'monitor',
      title: t(critical ? 'monitor.diskAlert.critTitle' : 'monitor.diskAlert.hotTitle', { name: label(d) }),
      body: t('monitor.diskAlert.hotBody', { dev: `/dev/${d.name}`, temp: Math.round(d.temp), max }),
      sticky: critical,
      actions: [{ id: 'open', label: t('monitor.diskAlert.open'), run: () => wm.open('monitor', { args: { tab: 'disks', disk: d.name, nonce: Date.now() } }) }],
    });
  }
};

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
    if (!s || s.standby || s.health === 'unknown') continue;
    const key = `${d.model || d.name}|${d.serial || d.name}`;
    const seen = ((settings.get().monitor || {}).diskHealth || {})[key];
    if (seen === s.health) continue;
    settings.set((all) => {
      const mon = all.monitor || {};
      return { ...all, monitor: { ...mon, diskHealth: { ...(mon.diskHealth || {}), [key]: s.health } } };
    });
    // the first time a disk is seen healthy, or when it gets better: nothing to say
    if (HEALTH_RANK[s.health] <= HEALTH_RANK[seen || 'ok']) continue;
    notify({
      app: 'monitor',
      title: t(s.health === 'failing' ? 'monitor.diskAlert.failTitle' : 'monitor.diskAlert.checkTitle', { name: label(d) }),
      body: t(s.health === 'failing' ? 'monitor.diskAlert.failBody' : 'monitor.diskAlert.checkBody', { dev: `/dev/${d.name}` }),
      sticky: s.health === 'failing',
      actions: [{ id: 'open', label: t('monitor.health.openDisks'), run: () => wm.open('disks', { args: { disk: d.name, nonce: Date.now() } }) }],
    });
  }
}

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
  setTimeout(() => { checkHealth(); setInterval(checkHealth, HEALTH_EVERY); }, HEALTH_FIRST);
  offerFormats(true);
  disks.watch(() => offerFormats(false));
}
