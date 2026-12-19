// Form validation with our own messages (forms are novalidate, so no browser bubbles).
// An error appears once the user has changed a field and left it, or tried to submit
// (the :user-invalid moment), and clears as soon as the field becomes valid.

import { tr } from './i18n.svelte';
import { createTouched } from './model/fields.ts';
import { createPressGate } from './model/press.ts';
import { announce } from './ui.svelte';

type Control = HTMLInputElement | HTMLTextAreaElement;

function labelOf(el: Control): string {
  const l = el.id ? document.querySelector(`label[for="${el.id}"]`) : null;
  return l?.textContent?.replace(/\*/g, '').trim() ?? '';
}

function message(el: Control): string | null {
  const other = el.dataset.differs ? (document.getElementById(el.dataset.differs) as HTMLInputElement | null) : null;
  if (other) el.setCustomValidity(el.value && el.value === other.value ? tr('不能与用户名相同') : '');
  const v = el.validity;
  if (!el.willValidate || v.valid) return null;
  if (v.valueMissing) return tr('请填写{label}', { label: labelOf(el) });
  if (v.tooShort) return tr('至少需要 {n} 个字符', { n: (el as HTMLInputElement).minLength });
  if (v.typeMismatch) return tr('请输入完整的网址，以 http:// 或 https:// 开头');
  if (v.patternMismatch) return el.dataset.patternMsg ?? tr('只能使用小写字母、数字和连字符，3–64 个字符');
  if (v.rangeUnderflow || v.rangeOverflow || v.badInput || v.stepMismatch)
    return tr('请输入 {min}–{max} 之间的整数', { min: (el as HTMLInputElement).min, max: (el as HTMLInputElement).max });
  if (v.customError) return el.validationMessage;
  return tr('内容无效');
}

// A field left by a press (on Save, on Sign in) is checked after that press, not in the middle of it: an error
// appearing between mouse-down and mouse-up moves the button from under the pointer (model/press.ts).
const press = createPressGate((work) => setTimeout(work));
document.addEventListener('pointerdown', press.down, true);
for (const end of ['pointerup', 'pointercancel']) document.addEventListener(end, press.up, true);
// a press that ends outside the window never reports its end here
addEventListener('blur', press.up);

const controls = (root: HTMLElement): Control[] =>
  Array.from(root.querySelectorAll<Control>('input[id], textarea[id]')).filter((el) => el.willValidate);

export class Validator {
  errors = $state<Record<string, string>>({});
  private touched = createTouched();

  private one(el: Control, speak: boolean): void {
    const was = this.errors[el.id];
    const err = message(el);
    if (err) this.errors[el.id] = err;
    else delete this.errors[el.id];
    if (err && err !== was && speak) announce(tr('{label}：{error}', { label: labelOf(el), error: err }), 400);
  }

  /** Svelte action for the form (or any container of fields). */
  attach = (root: HTMLElement): { destroy: () => void } => {
    const input = (ev: Event): void => {
      const el = ev.target as Control;
      if (!el.id || !el.willValidate) return;
      this.touched.touch(el.id);
      if (this.errors[el.id]) this.one(el, false);
      // a field that must differ from this one (a password from the user name) is right or wrong again now
      for (const dep of root.querySelectorAll<Control>(`[data-differs="${CSS.escape(el.id)}"]`))
        if (dep.id && (this.errors[dep.id] || this.touched.has(dep.id))) this.one(dep, false);
    };
    const out = (ev: FocusEvent): void => {
      const el = ev.target as Control;
      if (!el.id || !el.willValidate || !this.touched.has(el.id)) return;
      // The check may wait for the press to end. By then the press may have submitted the form and reset it: a
      // field that is no longer touched is not checked (no "required" flashes on a field just emptied), nor is a
      // field of a form that the press has closed.
      const still = this.touched.still(el.id);
      press.run(() => el.isConnected && el.willValidate && still() && this.one(el, true));
    };
    root.addEventListener('input', input);
    root.addEventListener('focusout', out);
    return {
      destroy: () => {
        root.removeEventListener('input', input);
        root.removeEventListener('focusout', out);
      },
    };
  };

  /** Validate every field (or only those with the ids in `only`); focus the first invalid one. */
  check(root: HTMLElement | null | undefined, only?: readonly string[]): boolean {
    if (!root) return true;
    const active = new Set<string>();
    let first: Control | null = null;
    for (const el of controls(root)) {
      active.add(el.id);
      if (only && !only.includes(el.id)) continue;
      const err = message(el);
      if (err) {
        this.errors[el.id] = err;
        first ??= el;
      } else delete this.errors[el.id];
    }
    // Sweep errors left on controls that became disabled or unmounted.
    for (const id of Object.keys(this.errors)) {
      if (only && !only.includes(id)) continue;
      if (!active.has(id)) {
        delete this.errors[id];
        this.touched.untouch(id);
      }
    }
    first?.focus();
    return !first;
  }

  /** Clear one field's error and touched state (e.g. when switching a control off). */
  clear(id: string): void {
    delete this.errors[id];
    this.touched.untouch(id);
  }

  /** Show a server-side error on a field and focus it. */
  fail(id: string, text: string): void {
    this.errors[id] = text;
    document.getElementById(id)?.focus();
    announce(text, 400);
  }

  reset(): void {
    this.errors = {};
    this.touched.reset();
  }
}
