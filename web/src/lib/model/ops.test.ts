import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  begin,
  type BulkOp,
  bulkRunning,
  busy,
  CLOSED,
  closedFor,
  editingId,
  type EditorOp,
  IDLE,
  proxyEditorKey,
  type PublicOp,
  toggleProxyEditor,
  withKey,
  withoutKey,
} from './ops.ts';

test('the editor: saving and unsubscribing exclude each other', () => {
  let op = IDLE as EditorOp;
  assert.equal(busy(op), false);
  const saving = begin(op, { is: 'saving' });
  assert.deepEqual(saving, { is: 'saving' });
  op = saving!;
  // unsubscribing while the save runs is refused, and so is a second save
  assert.equal(begin(op, { is: 'deleting' }), null);
  assert.equal(begin(op, { is: 'saving' }), null);
  assert.equal(busy(op), true);
  op = IDLE as EditorOp;
  assert.deepEqual(begin(op, { is: 'deleting' }), { is: 'deleting' });
});

test('begin: an action other than the one running type-checks, and is refused', () => {
  // `op` is narrowed to the one running action; asking for another is still a valid call
  const running = { is: 'saving' } as const;
  const refused: { is: 'deleting' } | null = begin(running, { is: 'deleting' } as const);
  assert.equal(refused, null);
  const turn: { is: 'deleting' } | null = begin(IDLE, { is: 'deleting' } as const);
  assert.deepEqual(turn, { is: 'deleting' });
});

test('the bulk bar: one request at a time, whichever button started it', () => {
  let op = IDLE as BulkOp;
  op = begin(op, { is: 'running', action: 'move' })!;
  assert.deepEqual(op, { is: 'running', action: 'move' });
  for (const action of ['move', 'network', 'pause', 'resume', 'refresh', 'delete'] as const) {
    assert.equal(begin(op, { is: 'running', action }), null, action);
  }
  assert.equal(bulkRunning(op, 'move'), true);
  assert.equal(bulkRunning(op, 'refresh'), false);
  assert.equal(bulkRunning(IDLE, 'move'), false);
  op = IDLE as BulkOp;
  assert.deepEqual(begin(op, { is: 'running', action: 'refresh' }), { is: 'running', action: 'refresh' });
});

test('the proxy form: the button of the open form closes it, another one switches', () => {
  const add = { is: 'create' } as const;
  const edit4 = { is: 'edit', id: 4 } as const;
  assert.deepEqual(toggleProxyEditor(CLOSED, add), add);
  assert.deepEqual(toggleProxyEditor(add, add), CLOSED);
  assert.deepEqual(toggleProxyEditor(CLOSED, edit4), edit4);
  assert.deepEqual(toggleProxyEditor(edit4, edit4), CLOSED);
  assert.deepEqual(toggleProxyEditor(edit4, { is: 'edit', id: 5 }), { is: 'edit', id: 5 });
  assert.deepEqual(toggleProxyEditor(edit4, add), add);
  assert.deepEqual(toggleProxyEditor(add, edit4), edit4);
  assert.equal(closedFor(edit4, edit4), CLOSED);
  const reopened = { ...edit4 };
  assert.equal(closedFor(reopened, edit4), reopened);
  assert.equal(closedFor({ ...add }, add).is, 'create');
});

test('the proxy form: adding is not editing proxy 0', () => {
  assert.equal(editingId({ is: 'create' }), null);
  assert.equal(editingId(CLOSED), null);
  assert.equal(editingId({ is: 'edit', id: 0 }), 0);
  assert.deepEqual(toggleProxyEditor({ is: 'edit', id: 0 }, { is: 'create' }), { is: 'create' });
  assert.deepEqual(toggleProxyEditor({ is: 'create' }, { is: 'edit', id: 0 }), { is: 'edit', id: 0 });
});

test('refreshing scopes: each scope has its own, and coming back to one finds it still running', () => {
  let running: ReadonlySet<string> = new Set();
  running = withKey(running, 'A');
  // switched to B and started its refresh
  running = withKey(running, 'B');
  // back to A: still running, so another refresh is refused
  assert.equal(running.has('A'), true);
  // B finishes: A is untouched
  running = withoutKey(running, 'B');
  assert.deepEqual([...running], ['A']);
  running = withoutKey(running, 'A');
  assert.equal(running.size, 0);
});

test('a set of keys is replaced, never changed in place, so a state holding it sees every change', () => {
  const none: ReadonlySet<string> = new Set();
  const one = withKey(none, 'A');
  assert.notEqual(one, none);
  assert.equal(none.size, 0);
  assert.equal(withKey(one, 'A'), one);
  assert.equal(withoutKey(one, 'Z'), one);
  assert.notEqual(withoutKey(one, 'A'), one);
  assert.equal(one.size, 1);
});

test('F-10 & F-11: PublicOp excludes saving vs rotating, and proxyEditorKey isolates concurrent saves per target', () => {
  let op = IDLE as PublicOp;
  op = begin(op, { is: 'saving' })!;
  assert.equal(begin(op, { is: 'rotating' }), null);
  op = IDLE as PublicOp;
  op = begin(op, { is: 'rotating' })!;
  assert.equal(begin(op, { is: 'saving' }), null);

  let saving: ReadonlySet<string> = new Set();
  const k1 = proxyEditorKey({ is: 'edit', id: 1 });
  const k2 = proxyEditorKey({ is: 'edit', id: 2 });
  const kc = proxyEditorKey({ is: 'create' });
  saving = withKey(saving, k1);
  assert.equal(saving.has(k1), true);
  assert.equal(saving.has(k2), false);
  assert.equal(saving.has(kc), false);
  saving = withKey(saving, k2);
  assert.equal(saving.has(k1), true);
  assert.equal(saving.has(k2), true);
});
