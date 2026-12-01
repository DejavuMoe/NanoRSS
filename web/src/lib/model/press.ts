// Work that must not happen in the middle of a press.

/**
 * A press that takes the focus away from a field is not over when the field loses it. Whatever changes the
 * layout between pointer-down and pointer-up (an error message appearing under the field) moves what is under
 * the pointer, and the click never reaches the button that was pressed. `run` does its work at once, or, while a
 * pointer is down, right after the press has ended and its click has been handled (`later`).
 */
export function createPressGate(later: (work: () => void) => void): { down: () => void; up: () => void; run: (work: () => void) => void } {
  let pressing = false;
  let waiting: (() => void) | null = null;
  return {
    down() {
      pressing = true;
    },
    up() {
      pressing = false;
      const work = waiting;
      waiting = null;
      if (work) later(work);
    },
    run(work) {
      if (pressing) waiting = work;
      else work();
    },
  };
}
