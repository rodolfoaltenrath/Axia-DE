// store_test.mjs — sdk/store.js: a listener is given the new state (it used to be given nothing, and a
// listener that read its argument saw undefined: the Overview's places never reached the session).
//
//   node tests/store_test.mjs        (from server/; run_suites.sh runs it when node exists)
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const { createStore } = await import(path.join(here, '../../sdk/store.js'));

let n = 0, bad = 0;
const eq = (name, got, want) => {
  n++;
  const a = JSON.stringify(got), b = JSON.stringify(want);
  if (a !== b) { bad++; console.error(`FAIL ${name}: ${a} != ${b}`); }
};

const store = createStore({ a: 1 });
const seen = [];
const off = store.subscribe((s) => seen.push(s));
store.set({ b: 2 });
eq('merged state', seen, [{ a: 1, b: 2 }]);
store.set((s) => ({ ...s, a: 3 }));
eq('function update', seen[1], { a: 3, b: 2 });
eq('same as get()', seen[1] === store.get(), true);
const count = createStore(5);
const counted = [];
const offCount = count.subscribe((v) => counted.push(v));
count.set(5);
eq('no change, no call', counted, []);
count.set(6);
eq('a value', counted, [6]);
offCount();
off();
store.set({ c: 4 });
eq('unsubscribed', seen.length, 2);

const nullary = createStore(0);
let calls = 0;
nullary.subscribe(() => { calls++; });
nullary.set(1);
eq('a listener that ignores its argument still works', calls, 1);

if (bad) { console.error(`${bad}/${n} failed`); process.exit(1); }
console.log(`store: ${n} checks passed`);
