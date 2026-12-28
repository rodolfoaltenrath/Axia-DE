// Shared shell mounts for compiled Rust apps. Rust owns their widgets, input and
// icons.
import { createElement as h } from 'react';
import { useAppWindow } from './components.jsx';
import { registerPrivacySection } from './privacy.js';
import { NativeView } from './nativeview.js';
import { NATIVE_FILES } from './nativefiles.js';
import { registerDockActions } from './dock.js';
import { standaloneDesktop } from './platform.js';

export function nativeApp(manifest) {
  if (manifest.dockActionsModel) {
    const model=lord.nativeApps.create(manifest.id);
    registerDockActions(manifest.id, () => {
      const services={};
      for (const [service, methods] of Object.entries(manifest.dockServices || {})) {
        services[service]={};
        for (const method of methods) { try { services[service][method]=lord[service]?.[method]?.() ?? null; } catch (_) { services[service][method]=null; } }
      }
      return model.request(JSON.stringify({ cmd: manifest.dockActionsModel, services, standalone: standaloneDesktop }));
    });
  }
  if (manifest.nativeView === 'files') {
    function FilesIcon({ size }) { return h(NativeView, { manifest: NATIVE_FILES, icon: size || 32 }); }
    FilesIcon.axiaNativeIconId = manifest.id;
    return { ...manifest, system: true, native: true,
      Component: function FilesHost() { const { args } = useAppWindow(); return h(NativeView, { manifest: NATIVE_FILES, args }); },
      Icon: FilesIcon };
  }
  if (manifest.nativeView !== 'rust') throw new Error('Unsupported compiled app view: ' + manifest.id);
  for (const section of manifest.privacy || []) registerPrivacySection({ id: section.id, order: section.order,
    Component: function NativePrivacySection() { return h(NativeView, { manifest, args: { section: section.section } }); } });
  function NativeAppIcon({ size }) { return h(NativeView, { manifest, icon: size || 32 }); }
  NativeAppIcon.axiaNativeIconId = manifest.id;
  return { ...manifest, system: true, native: true,
    Component: function NativeAppHost() { const { args } = useAppWindow(); return h(NativeView, { manifest, args }); },
    Icon: NativeAppIcon };
}
