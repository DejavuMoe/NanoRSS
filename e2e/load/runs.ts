// The load run (memory.ts) LOAD_RUNS times (default 5), with the budgets judged on the median. The allocator makes
// the peak of one run vary by a MiB or two from the next, so a single run is one noisy sample of the same load, and
// the median of five strays less often than that of three.
//
//   NANORSS_BIN=dist/amd64/nanorss BUDGET_PEAK_MIB=30 node e2e/load/runs.ts
//
// Takes the variables of memory.ts. A run that fails (an error, or a server that does not exit cleanly) fails the
// whole; LOAD_OUT receives every run and the medians as JSON.
import { spawnSync } from 'node:child_process';
import { appendFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

if (process.platform !== 'linux') {
  console.error('the load run reads /proc, so it runs on Linux only');
  process.exit(1);
}

interface Run {
  ok: boolean;
  peak_kib: number;
  steady_kib: number;
  cold_start_ms: number;
  error: string | null;
}

const { BUDGET_PEAK_MIB, BUDGET_STEADY_MIB, BUDGET_START_MS, LOAD_OUT, LOAD_RUNS, LOAD_CPUS, ...env } = process.env;
const count = Number(LOAD_RUNS ?? 5);
// Four CPUs as on a CI runner, so allocator/threading behaviour matches it.
const hasTaskset = spawnSync('taskset', ['--version'], { stdio: 'ignore' }).status === 0;
const cpus = LOAD_CPUS ?? (hasTaskset ? '0-3' : undefined);
console.log(`CPU pinning: ${cpus ? `taskset -c ${cpus}` : 'none (taskset unavailable)'}`);
const dir = mkdtempSync(path.join(tmpdir(), 'nanorss-load-'));
const script = path.join(import.meta.dirname, 'memory.ts');

const runs: Run[] = [];
for (let i = 1; i <= count; i++) {
  console.log(`\n== run ${i} of ${count}`);
  const out = path.join(dir, `run-${i}.json`);
  // The budgets stay here: one run alone does not fail for them.
  spawnSync(process.execPath, [script], {
    env: { ...env, LOAD_OUT: out, ...(cpus ? { LOAD_CPUS: cpus } : {}) },
    stdio: 'inherit',
  });
  try {
    runs.push(JSON.parse(readFileSync(out, 'utf8')) as Run);
  } catch {
    runs.push({ ok: false, peak_kib: Number.NaN, steady_kib: Number.NaN, cold_start_ms: Number.NaN, error: 'no result' });
  }
}
rmSync(dir, { recursive: true, force: true });

const median = (values: number[]): number => {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};
const budgets: [string, (r: Run) => number, string | undefined][] = [
  ['peak MiB', (r) => r.peak_kib / 1024, BUDGET_PEAK_MIB],
  ['steady MiB', (r) => r.steady_kib / 1024, BUDGET_STEADY_MIB],
  ['cold start ms', (r) => r.cold_start_ms, BUDGET_START_MS],
];
const verdicts = budgets.map(([name, of, max]) => {
  const values = runs.map(of);
  return { name, values, median: median(values), max: max === undefined ? null : Number(max) };
});
const failed = runs.filter((r) => !r.ok);
const over = verdicts.filter((v) => v.max !== null && !(v.median <= v.max));

const lines = verdicts.map(
  (v) =>
    `${v.max === null ? '    ' : over.includes(v) ? 'FAIL' : 'PASS'} ${v.name}: median ${v.median.toFixed(1)}` +
    ` of ${v.values.map((x) => x.toFixed(1)).join(' / ')}${v.max === null ? '' : ` (budget ${v.max})`}`,
);
console.log(`\n${count} runs\n${lines.join('\n')}`);
for (const r of failed) console.error(`a run failed: ${r.error ?? 'the server did not exit cleanly'}`);

if (LOAD_OUT) writeFileSync(LOAD_OUT, `${JSON.stringify({ runs, verdicts }, null, 2)}\n`);
if (env.GITHUB_STEP_SUMMARY) {
  const md = verdicts
    .filter((v) => v.max !== null)
    .map((v) => `${over.includes(v) ? '❌' : '✅'} ${v.name} median **${v.median.toFixed(1)}** of ${v.values.map((x) => x.toFixed(1)).join(' / ')} (budget ${v.max})`);
  appendFileSync(env.GITHUB_STEP_SUMMARY, `### Budgets over ${count} runs\n\n${md.join(' · ')}\n`);
}
process.exit(failed.length === 0 && over.length === 0 ? 0 : 1);
