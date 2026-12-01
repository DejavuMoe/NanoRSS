// Changes to a settings section that were not saved. They wait while the app is open.

/**
 * `kept[section]` is the section's form for as long as it differs from what is saved. The section reports it
 * (`keep`) and finds it there when it is opened again; the navigation marks the sections that have one.
 * `Forms` maps each section to the type of its form.
 */
export function createDrafts<Forms extends object>() {
  return {
    kept: {} as Partial<Forms>,
    /** What the section has on screen: its form while it has unsaved changes, `null` once it has none. */
    keep<K extends keyof Forms>(section: K, form: Forms[K] | null): void {
      if (form) this.kept[section] = form;
      else delete this.kept[section];
    },
    /** Closing the page now would lose something. */
    any(): boolean {
      return Object.keys(this.kept).length > 0;
    },
    /** The session ended: nothing of it waits for the next one. */
    clear(): void {
      this.kept = {};
    },
  };
}

/**
 * The ids that still name something. A form that waited may name a feed, a folder or a proxy that was deleted
 * meanwhile: the server refuses a save that names one, and the page has no row left to untick it with.
 */
export function known(ids: number[], list: { id: number }[]): number[] {
  return ids.filter((id) => list.some((x) => x.id === id));
}
