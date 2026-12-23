#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
process.chdir(repoRoot);

const inputs = [
  "index.html",
  "package.json",
  "package-lock.json",
  "svelte.config.js",
  "tsconfig.json",
  "vite.config.ts",
  "src",
  "public",
];

function collect(path, files) {
  if (!existsSync(path)) return;
  const stat = statSync(path);
  if (stat.isDirectory()) {
    for (const name of readdirSync(path).sort()) {
      collect(join(path, name), files);
    }
  } else if (stat.isFile()) {
    files.push(path);
  }
}

const files = [];
for (const input of inputs) collect(input, files);
files.sort();

const hash = createHash("sha256");
for (const file of files) {
  hash.update(relative(repoRoot, file));
  hash.update("\0");
  hash.update(readFileSync(file));
  hash.update("\0");
}
const digest = hash.digest("hex");

const stampPath = "node_modules/.cache/acliv-frontend-build.hash";
const distReady = existsSync("dist/index.html");
const previous = existsSync(stampPath) ? readFileSync(stampPath, "utf8").trim() : "";
if (distReady && previous === digest) {
  console.log("Frontend output is up to date; skipping Vite build.");
  process.exit(0);
}

const result =
  process.platform === "win32"
    ? spawnSync("npm run build", { stdio: "inherit", shell: true })
    : spawnSync("npm", ["run", "build"], { stdio: "inherit" });
if (result.error) {
  console.error(result.error);
  process.exit(1);
}
if (result.status !== 0) {
  process.exit(result.status ?? 1);
}
mkdirSync(dirname(stampPath), { recursive: true });
writeFileSync(stampPath, `${digest}\n`);
