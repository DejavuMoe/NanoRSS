// Confirming in place: which control is armed, and whether its action is running.

/*
 * Everything that asks "are you sure" asks in one way, in place: the first press arms the control and Cancel +
 * Confirm appear in the same spot; the second press runs it. Esc, Cancel or a press anywhere else puts it back,
 * but not while the confirmed action runs: its busy state stays on screen until it is over. Confirm ignores presses
 * within `guard` ms of arming, so neither a double click nor a held Enter can confirm. One control is armed at a
 * time.
 */
export type ArmIs = { is: 'idle' } | { is: 'armed'; key: string; at: number } | { is: 'running'; key: string };

export function createArm(now: () => number, guard: number) {
  return {
    state: { is: 'idle' } as ArmIs,
    /** Arm a control (a second control takes over from the first, unless that one is running). */
    set(key: string): void {
      if (this.state.is === 'running') return;
      this.state = { is: 'armed', key, at: now() };
    },
    /** Esc, Cancel, a press elsewhere: back to the trigger. Nothing happens while the action runs. */
    clear(): void {
      if (this.state.is === 'armed') this.state = { is: 'idle' };
    },
    /** Signed out: nothing stays armed, running or not. */
    reset(): void {
      this.state = { is: 'idle' };
    },
    is(key: string): boolean {
      return this.state.is !== 'idle' && this.state.key === key;
    },
    running(key?: string): boolean {
      return this.state.is === 'running' && (key == null || this.state.key === key);
    },
    /** False while the press that armed the control could still be the one confirming it. */
    ready(): boolean {
      return this.state.is === 'armed' && now() - this.state.at >= guard;
    },
    /** The confirming press: the action may run (true) only once, and only past the guard. */
    start(key: string): boolean {
      if (this.state.is !== 'armed' || this.state.key !== key || !this.ready()) return false;
      this.state = { is: 'running', key };
      return true;
    },
    /** The action is over: the control goes back to its trigger. */
    finish(key: string): void {
      if (this.is(key)) this.state = { is: 'idle' };
    },
  };
}
