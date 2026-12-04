// API errors in the interface language. The wording is decided in ./model/errors.ts: known codes get our own
// sentence; anything else leads with a sentence of ours and keeps the server's words as a secondary detail.

import { ApiError } from './api/client';
import { i18n, tr } from './i18n.svelte';
import { words } from './model/errors.ts';

const said = (e: unknown) => words(e, e instanceof ApiError ? e : null, tr, i18n.lang === 'zh-CN');

/** The error as the first of two sentences: without a full stop of its own. */
export const errorLead = (e: unknown): string => errorText(e).replace(/[。.]$/, '');

export const errorText = (e: unknown): string => said(e).text;

/** The server's own words when `errorText` did not use them (an English `internal error`), else null. */
export const errorDetail = (e: unknown): string | null => said(e).detail;
