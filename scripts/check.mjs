import { readdir, readFile, mkdtemp, rm } from 'node:fs/promises';
import { join, resolve, dirname, extname, relative } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const mode = process.argv[2] || '--all';
if (!['--all', '--validate', '--core'].includes(mode)) throw new Error('Usage: check.mjs [--all|--validate|--core]');
let failures = 0;
function run(command, args, quiet = false) {
  const result = spawnSync(command, args, { cwd: root, encoding: 'utf8', env: { ...process.env, CARGO_BUILD_JOBS: '1', CARGO_INCREMENTAL: '0' }, maxBuffer: 4 * 1024 * 1024 });
  if (result.error || result.status !== 0) { failures++; console.error(`FAIL ${command} ${args.join(' ')}`); if (!quiet) console.error(result.error?.message || result.stderr || result.stdout); }
  else console.log(`PASS ${command} ${args.join(' ')}`);
  return result;
}
const ignored = new Set(['.git', 'node_modules', 'target', 'dist', '.sdk']);
async function files(directory) {
  const result = [];
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    if (ignored.has(entry.name)) continue;
    const path = join(directory, entry.name);
    if (entry.isDirectory()) result.push(...await files(path));
    else if (entry.isFile()) result.push(path);
  }
  return result;
}
if (mode !== '--core') {
  for (const path of await files(root)) {
    if (['.mjs', '.js', '.cjs'].includes(extname(path))) run(process.execPath, ['--check', path]);
    if (!['.rs','.mjs','.js','.cjs','.json','.md','.toml','.yml','.yaml','.ps1','.cs','.txt','.example'].includes(extname(path)) && !/^\.env/.test(path.split(/[\\/]/).pop())) continue;
    const text = await readFile(path, 'utf8');
    // Never print matching text, values, or scanner subprocess diagnostics.
    if (/(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|AKIA[0-9A-Z]{16}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----)/.test(text)) {
      failures++; console.error(`Potential secret: ${relative(root,path)}`);
    }
  }
  const pluginRoot = process.env.MEWZICH_PLUGIN_ROOT || resolve(root, '..', 'MewZich-plugins');
  run(process.execPath, ['sdk/validate.mjs', pluginRoot]);
  // Not --all: that also formats vendored path dependencies and overflows the
  // Windows command line (os error 206).
  run('cargo', ['fmt', '-p', 'mewzich-core', '-p', 'mewzich-desktop', '-p', 'mewzich-decoder-sdk', '-p', 'mewzich-codec-host', '--check']);
  run('cargo', ['metadata', '--no-deps', '--offline', '--format-version', '1'], true);
}
if (mode !== '--validate') {
  const scratch = await mkdtemp(join(process.env.PI_SCRATCH_DIR || tmpdir(), 'mewzich-core-'));
  try {
    for (const name of ['lyrics', 'paths', 'dsp', 'identity']) {
      const binary = join(scratch, name + (process.platform === 'win32' ? '.exe' : ''));
      const compiled = run('rustc', ['--edition=2024', '--test', `crates/mewzich-core/src/${name}.rs`, '-o', binary]);
      if (!compiled.error && compiled.status === 0) run(binary, ['--test-threads=1']);
    }
  } finally { await rm(scratch, { recursive: true, force: true }); }
}
console.log('Lightweight checks only; no full workspace type check or dependency compilation.');
process.exitCode = failures ? 1 : 0;
