// Temporary transport for resident SMART reads (docs/MONITOR.md, "Disk temperature and health").
//
// Temperature sampling and notifications are owned by the resident Rust session service.
// Health: the Rust session schedules reads, persists health and delivers alerts. This adapter
// still obtains cached summaries through smart.refresh and sends the results back to the session.
// Both are off with settings.monitor.diskAlerts = false (the switch in Monitor → Disks).
import { smart, smartSummaries, diskAlertPrefs } from './smart.js';
import { notificationBridge } from './nativenotifications.js';
import { diskHealthBridge } from './nativediskhealth.js';

async function checkHealth(candidates) {
  if (!diskAlertPrefs()) return;
  for (const { disk: d, awake } of candidates || []) {
    const s = await smart.refresh(d, { awake });
    if (!s) continue;
    const reply = lord.nativeApps.request(JSON.stringify({cmd:'diskHealthResult',disk:d,summary:s}));
    for (const effect of reply?.effects || []) notificationBridge.perform?.(effect);
  }
}
diskHealthBridge.perform = (effect) => { checkHealth(effect.candidates).catch(e => console.error('disk health:', e)); };

// Publish the Rust fallback result for Monitor and Disks; alerts are already delivered natively.
diskHealthBridge.publish = ({ disk, summary }) => {
  if (disk?.name && summary) smartSummaries.set(all => {
    if ((all[disk.name]?.t || 0) > (summary.t || 0)) return all;
    return { ...all, [disk.name]: summary };
  });
};
