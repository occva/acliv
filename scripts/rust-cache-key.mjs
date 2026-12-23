#!/usr/bin/env node
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const args = process.argv.slice(2);
if (args.length === 0) {
  console.error("Usage: node scripts/rust-cache-key.mjs <Cargo.toml> <Cargo.lock> [...]");
  process.exit(2);
}

function normalizeManifest(text) {
  let section = "";
  return text
    .split(/\r?\n/)
    .map((line) => {
      const header = line.match(/^\s*\[([^\]]+)\]\s*$/);
      if (header) {
        section = header[1];
        return line;
      }
      if (
        (section === "package" || section === "workspace.package") &&
        /^\s*version\s*=\s*"[^"]*"\s*$/.test(line)
      ) {
        return line.replace(/"[^"]*"/, '"0.0.0"');
      }
      return line;
    })
    .join("\n");
}

function normalizeLock(text) {
  return text
    .split(/\r?\n/)
    .map((line) => line)
    .join("\n")
    .split(/(?=^\[\[package\]\]\s*$)/m)
    .map((block) => {
      if (/^source\s*=\s*"/m.test(block)) {
        return block;
      }
      return block.replace(/^version\s*=\s*"[^"]*"\s*$/m, 'version = "0.0.0"');
    })
    .join("");
}

const hash = createHash("sha256");
hash.update("acliv-rust-cache-v1\n");
try {
  hash.update(execFileSync("rustc", ["--version"], { encoding: "utf8" }).trim());
} catch {
  hash.update("rustc-unavailable");
}
hash.update("\n");

for (const path of args) {
  const text = readFileSync(path, "utf8");
  const normalized = /Cargo\.lock$/i.test(path)
    ? normalizeLock(text)
    : /Cargo\.toml$/i.test(path)
      ? normalizeManifest(text)
      : text;
  hash.update(`\n# ${path}\n${normalized}`);
}

process.stdout.write(`${hash.digest("hex").slice(0, 16)}\n`);
