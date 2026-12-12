// The shell owns the geometry; the theme only caches the bridge result per display.
const workAreas = new Map();
export function workAreaFor(p, d, menuAll) {
  const key = d.id ?? d, previous = workAreas.get(key), main = !!d.main, autohide = !!p.dockAutohide;
  if (previous && previous.x === d.x && previous.y === d.y && previous.w === d.w && previous.h === d.h
      && previous.main === main && previous.size === p.dockSize && previous.position === p.dockPosition
      && previous.autohide === autohide && previous.menuAll === menuAll) return { ...previous.area };
  const area = lord.wm.policy(JSON.stringify({ op: 'workArea', display: { x: d.x, y: d.y, w: d.w, h: d.h, main },
    size: p.dockSize, position: p.dockPosition, autohide, menuAll }));
  if (workAreas.size >= 32) workAreas.clear();
  workAreas.set(key, { x: d.x, y: d.y, w: d.w, h: d.h, main, size: p.dockSize, position: p.dockPosition, autohide, menuAll, area });
  return { ...area };
}
