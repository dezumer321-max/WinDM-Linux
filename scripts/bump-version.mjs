#!/usr/bin/env node
// Automatically bumps WinDM's version across all app, extension, and Cargo files.
//
// Usage:
//   node scripts/bump-version.mjs [patch|minor|major|X.Y.Z]
//
// When bumping (patch/minor/major), starts from the highest version between
// windm/src-tauri/tauri.conf.json and existing git v* tags so every release
// strictly increases the version number.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const arg = process.argv[2] ?? "patch";

const parse = (s) => {
  const m = String(s).trim().replace(/^v/, "").match(/^(\d+)\.(\d+)\.(\d+)/);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
};

const cmp = (a, b) => {
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
};

const fmt = (v) => `${v[0]}.${v[1]}.${v[2]}`;

function latestTagVersion() {
  try {
    const out = execFileSync("git", ["tag", "--list", "v*"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    });
    let best = null;
    for (const line of out.split(/\r?\n/)) {
      const v = parse(line);
      if (v && (!best || cmp(v, best) > 0)) best = v;
    }
    return best;
  } catch {
    return null;
  }
}

const tauriConfPath = path.join(root, "windm/src-tauri/tauri.conf.json");
const tauriConf = fs.readFileSync(tauriConfPath, "utf8");
const confMatch = tauriConf.match(/"version"\s*:\s*"([^"]+)"/);
if (!confMatch) throw new Error("Could not read version from windm/src-tauri/tauri.conf.json");

const confVer = parse(confMatch[1]);
if (!confVer) throw new Error(`Invalid version in tauri.conf.json: ${confMatch[1]}`);

let nextVer;
const explicit = parse(arg);
if (explicit && /^\d+\.\d+\.\d+$/.test(arg.replace(/^v/, ""))) {
  nextVer = explicit;
} else if (arg === "patch" || arg === "minor" || arg === "major") {
  const tagVer = latestTagVersion();
  const base = tagVer && cmp(tagVer, confVer) > 0 ? tagVer : confVer;
  if (arg === "major") nextVer = [base[0] + 1, 0, 0];
  else if (arg === "minor") nextVer = [base[0], base[1] + 1, 0];
  else nextVer = [base[0], base[1], base[2] + 1];
} else {
  throw new Error(`Invalid argument "${arg}". Expected patch, minor, major, or X.Y.Z.`);
}

const next = fmt(nextVer);

const jsonFiles = [
  "windm/src-tauri/tauri.conf.json",
  "windm/package.json",
  "extension-chrome/manifest.json",
  "extension-firefox/manifest.json",
];

for (const rel of jsonFiles) {
  const full = path.join(root, rel);
  const raw = fs.readFileSync(full, "utf8");
  const updated = raw.replace(/("version"\s*:\s*)"[^"]+"/, `$1"${next}"`);
  if (updated === raw && !raw.includes(`"version": "${next}"`)) {
    throw new Error(`Failed to update version in ${rel}`);
  }
  fs.writeFileSync(full, updated);
}

// windm/src-tauri/Cargo.toml (first version line under [package])
const cargoTomlPath = path.join(root, "windm/src-tauri/Cargo.toml");
const cargoToml = fs.readFileSync(cargoTomlPath, "utf8");
const updatedCargoToml = cargoToml.replace(
  /(\[package\][\s\S]*?^version\s*=\s*)"[^"]+"/m,
  `$1"${next}"`,
);
if (updatedCargoToml === cargoToml && !cargoToml.includes(`version = "${next}"`)) {
  throw new Error("Failed to update version in windm/src-tauri/Cargo.toml");
}
fs.writeFileSync(cargoTomlPath, updatedCargoToml);

// Cargo.lock ([[package]] name = "windm")
const cargoLockPath = path.join(root, "Cargo.lock");
const cargoLock = fs.readFileSync(cargoLockPath, "utf8");
const updatedCargoLock = cargoLock.replace(
  /(\[\[package\]\]\r?\nname = "windm"\r?\nversion = )"[^"]+"/,
  `$1"${next}"`,
);
if (updatedCargoLock === cargoLock && !cargoLock.includes(`name = "windm"\nversion = "${next}"`)) {
  throw new Error("Failed to update version in Cargo.lock");
}
fs.writeFileSync(cargoLockPath, updatedCargoLock);

process.stdout.write(`${next}\n`);
