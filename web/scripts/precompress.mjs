// Write `.br` and `.gz` next to every text file of the build, so the server
// sends compressed bytes without compressing at runtime (docs/design.md §10).
// Node built-ins only; runs after `vite build`.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';

const outDir = fileURLToPath(new URL('../dist/', import.meta.url));
const walk = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)],
  );

let raw = 0;
let sent = 0;
for (const file of walk(outDir)) {
  if (!/\.(js|css|html|svg|json)$/.test(file)) continue;
  const body = readFileSync(file);
  if (body.length < 1024) continue;
  const br = brotliCompressSync(body, {
    params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_SIZE_HINT]: body.length },
  });
  const gz = gzipSync(body, { level: 9 });
  if (br.length < body.length) writeFileSync(`${file}.br`, br);
  if (gz.length < body.length) writeFileSync(`${file}.gz`, gz);
  raw += body.length;
  sent += Math.min(br.length, body.length);
}
console.log(`precompressed ${(raw / 1024).toFixed(1)} KiB -> ${(sent / 1024).toFixed(1)} KiB (Brotli, text assets; CI measures GNU gzip -9 for JS and CSS)`);
