#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { readFileSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, resolve } from 'node:path';
import { mkdirSync } from 'node:fs';

function usage() {
  console.error(
    'Usage: node scripts/build-gpui-update-feed.mjs --version <x.y.z> --artifact <app.tar.gz> --signature <app.tar.gz.sig> --url <https://...> --output <acliv-update.json> [--notes-file <release-notes.md>] [--min-os 15.0] [--target darwin-aarch64] [--pub-date <ISO8601>]',
  );
}

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    if (!key.startsWith('--')) throw new Error(`Unexpected argument: ${key}`);
    const value = argv[i + 1];
    if (value === undefined || value.startsWith('--')) {
      throw new Error(`Missing value for ${key}`);
    }
    args[key.slice(2)] = value;
    i += 1;
  }
  return args;
}

function fail(message) {
  console.error(`build-gpui-update-feed: ${message}`);
  process.exit(1);
}

let args;
try {
  args = parseArgs(process.argv.slice(2));
} catch (error) {
  console.error(`build-gpui-update-feed: ${error.message}`);
  usage();
  process.exit(2);
}

const version = (args.version ?? '').replace(/^v/, '');
const artifact = args.artifact;
const signaturePath = args.signature;
const url = args.url;
const output = args.output;
const minOs = args['min-os'] ?? '15.0';
const target = args.target ?? 'darwin-aarch64';
const pubDate = args['pub-date'] ?? new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');

if (!version || !/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
  fail('--version must be a semantic version such as 1.0.30');
}
if (!artifact || !signaturePath || !url || !output) {
  usage();
  process.exit(2);
}
if (!url.startsWith('https://')) {
  fail('--url must be an https URL');
}
if (!minOs || !/^\d+\.\d+$/.test(minOs)) {
  fail('--min-os must look like 15.0');
}
if (target !== 'darwin-aarch64') {
  fail('only darwin-aarch64 is supported for GPUI desktop releases');
}

const artifactPath = resolve(artifact);
const sigPath = resolve(signaturePath);
const artifactStat = statSync(artifactPath);
if (!artifactStat.isFile() || artifactStat.size === 0) {
  fail('artifact must be a non-empty file');
}
if (artifactStat.size > 256 * 1024 * 1024) {
  fail('artifact exceeds the 256 MiB updater limit');
}

const signature = readFileSync(sigPath, 'utf8').trim();
if (!signature) {
  fail('signature file is empty');
}

const digest = createHash('sha256').update(readFileSync(artifactPath)).digest('hex');
let notes = '';
if (args['notes-file']) {
  notes = readFileSync(resolve(args['notes-file']), 'utf8').trim();
}

const manifest = {
  format: 1,
  version,
  notes,
  pub_date: pubDate,
  min_os: minOs,
  targets: {
    [target]: {
      url,
      sha256: digest,
      signature,
      size: artifactStat.size,
    },
  },
};

const outputPath = resolve(output);
mkdirSync(dirname(outputPath), { recursive: true });
writeFileSync(outputPath, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(
  `Wrote ${outputPath} (${basename(artifactPath)}, ${artifactStat.size} bytes, sha256=${digest})`,
);
