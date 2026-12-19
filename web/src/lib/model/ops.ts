// What a control is doing right now, as one value. Pure: no runes, no DOM (see ./purity.test.ts).

/** Two actions never run at once on the same control group: `begin` hands the turn to one and refuses the other. */
export const IDLE = { is: 'idle' } as const;

/**
 * The turn: `next` when nothing is running, `null` when something is (the press is ignored). What is asked for is
 * its own type: the control may be known to run one action (`{ is: 'saving' }`) and still be asked for another.
 */
export function begin<const N extends { is: string }>(op: { is: string }, next: N): N | null {
  return op.is === 'idle' ? next : null;
}

export const busy = (op: { is: string }): boolean => op.is !== 'idle';

/** A subscription's editor: saving the form and unsubscribing exclude each other. */
export type EditorOp = typeof IDLE | { is: 'saving' } | { is: 'deleting' };

/** The public page: saving and rotating the address exclude each other. */
export type PublicOp = typeof IDLE | { is: 'saving' } | { is: 'rotating' };

/** What the picked subscriptions can be told at once. */
export type BulkAction = 'move' | 'network' | 'pause' | 'resume' | 'refresh' | 'delete';

/** The bulk bar: one request in flight, whichever button started it. */
export type BulkOp = typeof IDLE | { is: 'running'; action: BulkAction };

export const bulkRunning = (op: BulkOp, action: BulkAction): boolean => op.is === 'running' && op.action === action;

/** The proxy page's form: shut, adding a proxy, or editing one. */
export type ProxyEditor = { is: 'closed' } | { is: 'create' } | { is: 'edit'; id: number };

export const CLOSED: ProxyEditor = { is: 'closed' };

/** Both name the same form: adding, or editing the same proxy (or both shut). */
const sameEditor = (a: ProxyEditor, b: ProxyEditor): boolean => a.is === b.is && editingId(a) === editingId(b);

/** Key isolating in-flight saves per proxy editor target (`'create'` or `'edit:<id>'`). */
export const proxyEditorKey = (e: ProxyEditor): string => (e.is === 'edit' ? `edit:${e.id}` : e.is);

/** The button of a form was pressed again: the form it opened closes, any other one opens in its place. */
export const toggleProxyEditor = (now: ProxyEditor, target: Exclude<ProxyEditor, { is: 'closed' }>): ProxyEditor =>
  sameEditor(now, target) ? CLOSED : target;

/** The form that was shut by an answer: `now` stays as it is unless it is the one `was` asked from. */
export const closedFor = (now: ProxyEditor, was: ProxyEditor): ProxyEditor => (now === was ? CLOSED : now);

/** The id of the proxy being edited, or null (adding, or shut). */
export const editingId = (e: ProxyEditor): number | null => (e.is === 'edit' ? e.id : null);

/** A set of keys with something running (a scope's refresh); never changed in place, so a `$state` sees each change. */
export const withKey = <K>(keys: ReadonlySet<K>, key: K): ReadonlySet<K> => (keys.has(key) ? keys : new Set(keys).add(key));

export function withoutKey<K>(keys: ReadonlySet<K>, key: K): ReadonlySet<K> {
  if (!keys.has(key)) return keys;
  const next = new Set(keys);
  next.delete(key);
  return next;
}
