# State models

Plain TypeScript: no runes, no DOM, no imports from `.svelte` or `.svelte.ts` files. Everything a model needs
from outside (the API, counters, settings) is passed in, so `node --test` runs it as it is (`pnpm test`).

| File | What it decides |
|---|---|
| `entries.ts` | The reader's list (`ListState`), the open entry (`DetailState`), its full text (`FullState`), optimistic read / star, and where each loaded entry sits (`indexOf`, `find`: no scan, also to drop the repeats of a next page) |
| `boot.ts` | The one phase the app is in before the reader: starting, failed (only the session read can fail it), setup, signed out, loading, ready |
| `load.ts` | What a page reads when it opens: loading, ready or failed. A failure stays on screen until the retry is answered. `createShared()`: the shared data in parts; a part never read is failed for the views that need it, a later failed reload keeps what is on screen |
| `errors.ts` | An error in the interface language: known codes in our words, anything else a sentence of ours with the server's words as a secondary detail |
| `settings.ts` | The General page's form and its way to and from the stored settings (a form is not `Settings`: it cannot be converted twice) |
| `drafts.ts` | Unsaved changes of a settings section: its form waits while other sections are used, until it is saved, discarded or the session ends. `known()`: what a form that waited may still name |
| `public.ts` | The public page's form, what counts as a change to it (not the order of the ticks), and the form that waited without the feeds and folders deleted meanwhile |
| `proxies.ts` | The proxy form and the body of a save: the password is left out (keep), a new value (replace) or `null` (remove) |
| `feeds.ts` | The subscriptions page: what it lists (folder filter, search box, the problems tab, which keeps a feed that recovers in its row), how it groups and which picks a filter drops; the editor's form and what a save, a test fetch and "subscribe again" send |
| `ops.ts` | What a control group is doing, as one value: the editor's `EditorOp` (saving and unsubscribing exclude each other), the bulk bar's `BulkOp` (one request at a time), the proxy page's form (`closed`, `create`, `edit`), the scopes whose refresh is running |
| `tombstones.ts` | Unsubscribed feeds stay out, told apart by id and `created_at` (the server reuses ids): a late reply (an edit, a bulk answer, a list asked for before the delete) never brings one back, and a new feed that took the id is never held back |
| `flash.ts` | A result said in place, then gone: a timer clears only the message it was started for |
| `press.ts` | Work that waits for a press to end (a field error must not appear between mouse-down and mouse-up) |
| `async.ts` | `latest()`: only the newest request writes its answer. `single()`: an action runs once at a time. `newest()`: saves run one at a time and only the last value handed over is sent. `optimistic()`: a change is on screen at once, and what the server last confirmed comes back when its save fails |

Conventions:

- A status is a discriminated union on `is` (`{ is: 'failed'; error }`), never a set of booleans. Views switch on
  it; a state that cannot be drawn should not be representable.
- Errors are stored as thrown. The view words them with `errorText()`, so they follow the interface language.
- A store wraps a model in `$state` (`stores/entries.svelte.ts`). Components read the state and call the methods;
  they do not keep a second copy of it.
- An answer may only be written by the request that is still current: take `current = seq.begin()` before the
  `await`, check `current()` after it.
- A control that runs one action at a time uses `Task` (`../task.svelte.ts`) and shows `task.busy` as `aria-busy`.
  The stylesheet draws the busy state from that attribute; there is no busy class.
- Every transition that guards against a race has a test named after what the user would have seen.
