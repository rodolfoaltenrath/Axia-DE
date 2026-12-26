// Keyboard conventions are independent of the visual theme: macOS-style keys unless the user
// chose the Linux/Windows-style ones.
export function shortcutProfile(value) {
  return value === 'linux' ? 'linux' : 'macos';
}

// Rust owns the profile tables. Fetch once per context; entries contain callbacks
// and must retain their original identity when no override is defined.
let bindings;
function profiles() {
  if (!bindings) {
    const reply = lord.launcher.request(JSON.stringify({ op: 'shortcutProfile', cmd: 'bindings' }));
    if (!reply || reply.error || !reply.macos || !reply.linux) throw new Error('shortcut profile unavailable');
    bindings = reply;
  }
  return bindings;
}

export function profileEntry(entry, profile) {
  const table = profiles()[profile === 'linux' ? 'linux' : 'macos'];
  const keys = Object.prototype.hasOwnProperty.call(table, entry.id) ? table[entry.id] : undefined;
  return keys ? { ...entry, keys, show: undefined } : entry;
}
