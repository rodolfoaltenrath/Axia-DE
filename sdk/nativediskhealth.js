// Compatibility publication for SDK clients; SMART scheduling and reads are native.
import { smartSummaries } from './smart.js';
export function publishDiskHealth({ disk, summary }) {
  if (disk?.name && summary) smartSummaries.set(all => {
    if ((all[disk.name]?.t || 0) > (summary.t || 0)) return all;
    return { ...all, [disk.name]: summary };
  });
}
