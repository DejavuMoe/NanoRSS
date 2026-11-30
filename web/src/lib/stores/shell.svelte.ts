// App-wide UI state: which modal is open, and the reader actions the command palette can run.

export type DialogKind = 'add' | 'help' | 'command' | null;

export interface ReaderActions {
  canMarkAll: () => boolean;
  markAll: () => void;
  reload: () => void;
  hasEntry: () => boolean;
  zen: () => boolean;
  toggleZen: () => void;
}

class Shell {
  dialog = $state<DialogKind>(null);
  /** Bumped on every open of the add dialog, so it starts fresh. */
  addSeq = $state(0);
  /** Registered while the reader is mounted. */
  reader = $state<ReaderActions | null>(null);

  open(kind: Exclude<DialogKind, null>): void {
    if (kind === 'add') this.addSeq++;
    this.dialog = kind;
  }
  close(): void {
    this.dialog = null;
  }
}

export const shell = new Shell();
