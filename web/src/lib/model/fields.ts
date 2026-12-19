// Which fields of a form may show an error yet. Pure: the DOM side is ../validate.svelte.ts.

/**
 * An error appears once the user has changed a field and left it, or tried to submit. A check that has to wait for
 * a press to end (model/press.ts) asks again when it finally runs (`still`): a form that was submitted or reset in
 * the meantime has no touched fields, and must not flash a "required" error on a field it just emptied.
 */
export function createTouched() {
  const touched = new Set<string>();
  let round = 0;
  return {
    touch(id: string): void {
      touched.add(id);
    },
    untouch(id: string): void {
      touched.delete(id);
    },
    has(id: string): boolean {
      return touched.has(id);
    },
    /** The form starts over: nothing is touched, and checks still waiting are void. */
    reset(): void {
      touched.clear();
      round++;
    },
    /** For a check that runs later: true then only if the field is still touched and the form did not start over. */
    still(id: string): () => boolean {
      const mine = round;
      return () => mine === round && touched.has(id);
    },
  };
}

/**
 * Rebuild `aria-describedby` for a field control by stripping only `${id}-hint` and `${id}-error` from the current
 * attribute and re-attaching the active ones, so dynamic external descriptions (like `login-err`) are never lost.
 */
export function mergeDescribedBy(current: string | null, id: string, hint: boolean, error: boolean): string {
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const own = (current ?? '')
    .split(/\s+/)
    .filter((tok) => tok && tok !== hintId && tok !== errorId);
  return [hint && hintId, ...own, error && errorId].filter(Boolean).join(' ');
}
