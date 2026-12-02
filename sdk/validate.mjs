import Ajv2020 from 'ajv/dist/2020.js';
import { readFile, readdir, stat } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const schema = JSON.parse(await readFile(new URL('./plugin.schema.json', import.meta.url), 'utf8'));
const validate = new Ajv2020({ allErrors: true, strict: true }).compile(schema);
export const API_VERSION = 1;
export function validateManifest(bytes, label = 'plugin.json') {
  if (Buffer.byteLength(bytes) > 65536) throw new Error(`${label}: manifest exceeds 64 KiB`);
  let manifest;
  try { manifest = JSON.parse(bytes); } catch { throw new Error(`${label}: invalid JSON`); }
  if (!validate(manifest)) {
    throw new Error(`${label}: ${validate.errors.map(e => `${e.instancePath || '/'} ${e.message}`).join('; ')}`);
  }
  return manifest;
}
export async function validateRepository(directory) {
  const root = resolve(directory);
  const entries = (await readdir(root, { withFileTypes: true })).filter(e => e.isDirectory() && !e.name.startsWith('.')).sort((a, b) => a.name.localeCompare(b.name));
  const manifests = [];
  const ids = new Set();
  for (const entry of entries) {
    const file = join(root, entry.name, 'plugin.json');
    let info;
    try { info = await stat(file); } catch (error) { if (error.code === 'ENOENT') continue; throw error; }
    if (!info.isFile()) throw new Error(`${entry.name}: plugin.json must be a file`);
    if (info.size > 65536) throw new Error(`${entry.name}: manifest exceeds 64 KiB`);
    const bytes = await readFile(file);
    const manifest = validateManifest(bytes, entry.name);
    if (ids.has(manifest.id)) throw new Error(`${entry.name}: duplicate plugin ID`);
    ids.add(manifest.id);
    manifests.push({ directory: entry.name, path: file, manifest, bytes });
    if (manifests.length > 32) throw new Error('Repository exceeds 32 plugins');
  }
  if (!manifests.length) throw new Error('No first-level plugin.json found');
  return manifests;
}
if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  try {
    if (!process.argv[2]) throw new Error('Usage: node sdk/validate.mjs PLUGIN_REPOSITORY');
    const manifests = await validateRepository(process.argv[2]);
    console.log(`Validated ${manifests.length} plugins against API ${API_VERSION}`);
    for (const { manifest } of manifests) console.log(`  ${manifest.id} ${manifest.version}`);
  } catch (error) { console.error(error.message); process.exitCode = 1; }
}
