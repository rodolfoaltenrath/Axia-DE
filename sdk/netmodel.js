// netmodel.js — compatibility API for Monitor → Network (docs/MONITOR.md).
// Search, CIDR, filtering and grouping use the local Rust model; this adapter
// preserves flow identities, callbacks and JavaScript locale sorting.
//
// The input is a flat list of flows, one per (app, destination, port):
//   { app, appName, name, addr, port, proto: 'tcp'|'udp'|'other', dir: 'out'|'in', rx, tx, rateRx, rateTx,
//     cc, scope, conns, denied, last, listed, system }
//   name: the name the system resolver gave for addr (or null), names: all of them (a CNAME chain);
//   last: ms of the last activity;
//   listed: the id of a subscribed blocklist that covers it (or null); system: an essential system
//   service (name resolution, time, the network service), shown but never blockable.
//
//   const q = parseSearch('app:firefox port:443 video');   // { chips: [{type:'app',value:'firefox'},…], rest: 'video' }
//   const shown = filterFlows(flows, { dir: 'all', proto: 'all', status: 'all' }, q, { hasRule });
//   const tree = sortTree(groupFlows(shown, 'app'), 'most');
//   // [{ key, kind: 'app'|'domain'|'ip'|'port'|'country', label, rx, tx, rateRx, rateTx, conns, denied,
//   //    last, flows, children: [...] }]

// LordOS's own parts that use the network, each a row of its own (0.8.5): label key, the built-in app
// whose icon it shows (or a glyph), whether the firewall can block it, and what blocking it means.
//   lordos:<name>  in its own scope (sec/netconn.h): the kernel enforces its rules
//   system:<name>  an essential system service: shown, never blocked
//   lordos:vpn     the VPN tunnels (their interfaces' counters): shown, managed in Settings → Network
export const COMPONENTS = {
  'lordos:mail': { label: 'monitor.comp.mail', icon: 'mail', hint: 'monitor.comp.mailHint' },
  'lordos:store': { label: 'monitor.comp.store', icon: 'store', hint: 'monitor.comp.storeHint', warn: 'monitor.comp.storeWarn' },
  'lordos:print': { label: 'monitor.comp.print', glyph: 'printer', hint: 'monitor.comp.printHint' },
  'lordos:terminal': { label: 'monitor.comp.terminal', icon: 'terminal', hint: 'monitor.comp.terminalHint' },
  'lordos:lan': { label: 'monitor.comp.lan', glyph: 'network', hint: 'monitor.comp.lanHint' },
  'lordos:lists': { label: 'monitor.comp.lists', glyph: 'shield', hint: 'monitor.comp.listsHint' },
  'lordos:vpn': { label: 'monitor.comp.vpn', glyph: 'tunnel', hint: 'monitor.comp.vpnHint', system: true },
  'system:dns': { label: 'monitor.comp.dns', glyph: 'dns', hint: 'monitor.comp.dnsHint', system: true },
  'system:time': { label: 'monitor.comp.time', glyph: 'clock', hint: 'monitor.comp.timeHint', system: true },
  'system:network': { label: 'monitor.comp.network', glyph: 'network', hint: 'monitor.comp.networkHint', system: true },
};
export const isSystemId = (id) => !!COMPONENTS[id]?.system || /^system:/.test(id || '');

export const CHIP_TYPES = ['app', 'domain', 'ip', 'port', 'proto', 'country'];
export const GROUPS = ['app', 'domain', 'ip', 'port', 'country'];
export const SORTS = ['name', 'most', 'least', 'recent', 'conns'];

// Pure model rules execute locally in Rust in both the session and app hosts.
const model = (op, args = {}) => lord.networkModel(JSON.stringify({ op, ...args }));
export const parseCidr = (text) => typeof text === 'string' ? model('cidr', { text }) : null;
export const cidrContains = (cidr, addr) => model('contains', { cidr, addr });
export const chipFor = (token) => model('chip', { text: String(token || '') });
export const parseSearch = (text, commit = false) => model('search', { text: String(text || ''), commit: !!commit });
export function addChips(list, more) {
  const out = [...(list || [])];
  for (const c of more || []) if (c && !out.some((x) => x.type === c.type && x.value === c.value)) out.push(c);
  return out;
}
const needsCountry = (q) => !!q.rest || (q.chips || []).some((c) => c.type === 'country' && c.value.length !== 2);
// The native model only needs these fields; retain the caller's original flow objects.
const facts = ({ app, appName, name, names, addr, port, proto, dir, rx, tx, rateRx, rateTx, cc, scope, conns, denied, blocked, last, listed, system }) =>
  ({ app, appName, name, names, addr, port, proto, dir, rx, tx, rateRx, rateTx, cc, scope, conns, denied, blocked, last, listed, system });
export function matchesSearch(flow, search = {}, countryName) {
  return model('matches', { flow: facts(flow), search, country: needsCountry(search) ? countryName?.(flow.cc) || '' : '' });
}
export function filterFlows(flows, filters = {}, search = {}, ctx = {}) {
  const rows = flows || [], { dir = 'all', proto = 'all', status = 'all' } = filters;
  const eligible = (f) => (dir === 'all' || f.dir === dir) && (proto === 'all' || f.proto === proto);
  const metadata = rows.map((f) => {
    if (!eligible(f) || (status === 'allowed' && (f.denied || f.blocked)) || (status === 'denied' && !(f.denied || f.blocked))) return {};
    const rule = status === 'rules' && !!ctx.hasRule?.(f);
    if (status === 'rules' && !rule) return {};
    return { rule, country: needsCountry(search) ? ctx.countryName?.(f.cc) || '' : '' };
  });
  return model('filter', { flows: rows.map(facts), filters, search,
    rules: metadata.map((m) => !!m.rule), countries: metadata.map((m) => m.country || '') }).map((i) => rows[i]);
}
export function groupFlows(flows, group = 'app') {
  const rows = flows || [];
  const adopt = (nodes) => nodes.map((node) => {
    const { key, kind, label, rx, tx, rateRx, rateTx, conns, denied, blocked, last, listed, system } = node;
    const details = kind === 'app' ? { app: node.app } : kind === 'domain' ? { name: node.name }
      : kind === 'ip' ? { addr: node.addr } : kind === 'port' ? { port: node.port, proto: node.proto, dir: node.dir }
        : { cc: node.cc, scope: node.scope };
    return { key, kind, label, ...details, rx, tx, rateRx, rateTx, conns, denied, blocked, last, listed, system,
      flows: node.flows.map((i) => rows[i]), children: adopt(node.children) };
  });
  return adopt(model('group', { flows: rows.map(facts), group }));
}

const total = (n) => (n.rx || 0) + (n.tx || 0);
const cmp = {
  name: (a, b) => String(a.label).localeCompare(String(b.label)),
  most: (a, b) => total(b) - total(a) || b.conns - a.conns || String(a.label).localeCompare(String(b.label)),
  least: (a, b) => total(a) - total(b) || a.conns - b.conns || String(a.label).localeCompare(String(b.label)),
  recent: (a, b) => (b.last || 0) - (a.last || 0) || total(b) - total(a),
  conns: (a, b) => b.conns - a.conns || total(b) - total(a),
};

// Sorts every level (ports always by number under their parent).
export function sortTree(nodes, sort = 'most') {
  const f = cmp[sort] || cmp.most;
  return [...(nodes || [])].sort((a, b) => (a.kind === 'port' && b.kind === 'port' && sort === 'name' ? Number(a.port) - Number(b.port) : f(a, b)))
    .map((n) => ({ ...n, children: sortTree(n.children, sort) }));
}

// The first `shown` children, and how many more ("N more…").
export function fold(children, shown = 8, all = false) {
  const list = children || [];
  if (all || list.length <= shown) return { list, more: 0 };
  return { list: list.slice(0, shown), more: list.length - shown };
}

// The view settings kept per user (settings.monitor.netView), with defaults and only known values.
export function normView(v) {
  const { group, dir, proto, status, sort } = model('view', { value: v });
  return { group, dir, proto, status, sort };
}
