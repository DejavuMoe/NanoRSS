// One action at a time, with a busy state the control can show.

/**
 * `run` starts the action unless it is already running (a second press is ignored and resolves to undefined);
 * `busy` is true from the start to the end of a run, whether it succeeds or throws.
 */
export class Task {
  busy = $state(false);

  async run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    if (this.busy) return undefined;
    this.busy = true;
    try {
      return await fn();
    } finally {
      this.busy = false;
    }
  }
}
