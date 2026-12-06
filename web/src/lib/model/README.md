# State models

Plain TypeScript that `node --test` runs as it is (`purity.test.ts` enforces: no runes, no DOM, no `.svelte` imports).

- A store wraps a model in `$state` (`stores/entries.svelte.ts`). Components read it and call its methods; they do
  not keep a second copy.
- Every transition that guards against a race has a test named after what the user would have seen.
