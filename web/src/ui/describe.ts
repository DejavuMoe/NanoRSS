import { mergeDescribedBy } from '../lib/model/fields.ts';

// Point a control at its hint and (only while shown) its error, and mark it invalid.
export function describe(id: string, hint: boolean, error: string | null | undefined): void {
  const el = document.getElementById(id);
  if (!el) return;
  const ids = mergeDescribedBy(el.getAttribute('aria-describedby'), id, hint, !!error);
  if (ids) el.setAttribute('aria-describedby', ids);
  else el.removeAttribute('aria-describedby');
  if (error) el.setAttribute('aria-invalid', 'true');
  else el.removeAttribute('aria-invalid');
}
