#!/usr/bin/env node
// The @react-native-gpui packages the modules build against that are not on npm:
// they come from the commit in runtime-pin.json. Run after `npm ci` to install
// them over the npm copies in node_modules:
//
//   node scripts/runtime.mjs
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptsDir = path.dirname(fileURLToPath(import.meta.url));

export const RUNTIME_PACKAGES = ['cli', 'core'];

/** Checks out the pinned commit into a new temporary directory. */
export function fetchRuntime() {
  const pin = JSON.parse(
    fs.readFileSync(path.join(scriptsDir, 'runtime-pin.json'), 'utf8'),
  );
  const checkout = fs.mkdtempSync(path.join(os.tmpdir(), 'rn-gpui-runtime-'));
  const git = (...args) =>
    execFileSync('git', args, { cwd: checkout, stdio: 'inherit' });
  git('init', '--quiet');
  git('fetch', '--quiet', '--depth', '1', pin.repository, pin.commit);
  git('checkout', '--quiet', 'FETCH_HEAD');
  return checkout;
}

/** Runs `npm pack` in a package directory and returns its report. */
export function npmPack(dir, args) {
  const output = execFileSync('npm', ['pack', '--json', ...args], {
    cwd: dir,
    encoding: 'utf8',
    shell: process.platform === 'win32',
  });
  return JSON.parse(output)[0];
}

function installIntoRepository() {
  const checkout = fetchRuntime();
  for (const name of RUNTIME_PACKAGES) {
    const source = path.join(checkout, 'packages', name);
    const target = path.join(
      scriptsDir,
      '../node_modules/@react-native-gpui',
      name,
    );
    fs.rmSync(target, { recursive: true, force: true });
    for (const file of npmPack(source, ['--dry-run']).files) {
      fs.cpSync(path.join(source, file.path), path.join(target, file.path));
    }
  }
  fs.rmSync(checkout, { recursive: true, force: true });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) installIntoRepository();
