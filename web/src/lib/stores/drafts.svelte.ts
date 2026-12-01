// Unsaved changes of the settings sections that keep them (General, the public page), for as long as the app is
// open. A section stores the form it has on screen, so what waits here is exactly what was typed last.
import { createDrafts } from '../model/drafts.ts';
import type { PublicForm } from '../model/public.ts';
import type { SettingsForm } from '../model/settings.ts';

export const drafts = $state(createDrafts<{ general: SettingsForm; public: PublicForm }>());
