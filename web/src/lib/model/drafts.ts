// Changes to a settings section that were not saved. They wait while the app is open.

/** A form of its own: what waits is never the object a page goes on editing, nor the one it gets back. */
const copy = <T>(form: T): T => JSON.parse(JSON.stringify(form)) as T;

/**
 * `kept[section]` is the section's form for as long as it differs from what is saved. The section reports it
 * (`keep`) and finds it there when it is opened again (`get`); the navigation marks the sections that have one.
 * `Forms` maps each section to the type of its form. Forms are copied in and out, so typing in a form on screen
 * changes what waits only when the section reports it again.
 */
export function createDrafts<Forms extends object>() {
  return {
    kept: {} as Partial<Forms>,
    /** What the section has on screen: its form while it has unsaved changes, `null` once it has none. */
    keep<K extends keyof Forms>(section: K, form: Forms[K] | null): void {
      if (form) this.kept[section] = copy(form);
      else delete this.kept[section];
    },
    /** The form that waited for the section, as a copy to edit; undefined when nothing waits. */
    get<K extends keyof Forms>(section: K): Forms[K] | undefined {
      const form = this.kept[section];
      return form === undefined ? undefined : copy(form as Forms[K]);
    },
    /**
     * Something a waiting form may name was deleted (a folder, a proxy, feeds). The form forgets it now: an id the
     * server hands out again later must not come back ticked, as if it were the one that was deleted.
     */
    revise<K extends keyof Forms>(section: K, fn: (form: Forms[K]) => Forms[K]): void {
      const form = this.kept[section];
      if (form !== undefined) this.kept[section] = fn(copy(form as Forms[K]));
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
