import { spawnSync } from 'node:child_process';
import { writeFile, mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const [helper, library, directory] = process.argv.slice(2);
assert(helper && library && directory, 'Usage: codec-smoke.mjs HOST LIBRARY SCRATCH');
await mkdir(directory, { recursive: true });
const file = join(directory, '测试音轨.wav');
const frames = 4800, channels = 2, rate = 48000;
const data = Buffer.alloc(frames * channels * 2);
const values = [0, 8192, -8192, 32767];
for (let i=0;i<frames*channels;i++) data.writeInt16LE(values[i%4], i*2);
const wav = Buffer.alloc(44 + data.length);
wav.write('RIFF',0); wav.writeUInt32LE(36+data.length,4); wav.write('WAVEfmt ',8);
wav.writeUInt32LE(16,16); wav.writeUInt16LE(1,20); wav.writeUInt16LE(channels,22);
wav.writeUInt32LE(rate,24); wav.writeUInt32LE(rate*channels*2,28); wav.writeUInt16LE(channels*2,32);
wav.writeUInt16LE(16,34); wav.write('data',36); wav.writeUInt32LE(data.length,40); data.copy(wav,44);
await writeFile(file,wav);
function run(args) {
  const result=spawnSync(helper,args,{encoding:null,timeout:5000,maxBuffer:1024*1024,windowsHide:true});
  assert.equal(result.error,undefined,result.error?.message); return result;
}
const probe=run(['--probe',library]); assert.equal(probe.status,0,probe.stderr.toString());
assert.equal(JSON.parse(probe.stdout.toString()).id,'com.mewzich.wav-reference');
const full=run(['--decode',library,file,'0']); assert.equal(full.status,0,full.stderr.toString());
assert.equal(full.stdout.subarray(0,8).toString(),'MZPCM001');
assert.equal(full.stdout.readUInt32LE(8),rate); assert.equal(full.stdout.readUInt16LE(12),channels);
assert.equal(full.stdout.readBigUInt64LE(16),BigInt(frames)); assert.equal(full.stdout.length,32+frames*channels*4);
for(let i=0;i<32;i++) assert.equal(full.stdout.readFloatLE(32+i*4),values[i%4]/32768);
const seek=run(['--decode',library,file,'50']); assert.equal(seek.status,0,seek.stderr.toString());
assert.equal(seek.stdout.length,32+2400*channels*4);
const invalid=join(directory,'invalid.wav'); await writeFile(invalid,'not wave');
assert.notEqual(run(['--decode',library,invalid]).status,0);
assert.notEqual(run(['--probe',file]).status,0);
console.log('Native codec smoke: metadata, Unicode path, PCM values/frame count, seek, corrupt input, incompatible library: PASS');
