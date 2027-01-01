import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, test } from 'vitest';
import { applyHunks, parsePatch } from './patch-sources.mjs';

const PATCH = `--- a/lib/a.cpp
+++ b/lib/a.cpp
@@ -1,3 +1,4 @@
 #include <a>
+#include <b>

 int main() {}
`;

describe('parsePatch', () => {
  test('reads each file and its hunks, including blank context lines', () => {
    const [file] = parsePatch(PATCH);
    expect(file.path).toBe('lib/a.cpp');
    expect(file.hunks).toEqual([
      {
        start: 1,
        old: ['#include <a>', '', 'int main() {}'],
        new: ['#include <a>', '#include <b>', '', 'int main() {}'],
      },
    ]);
  });
});

describe('applyHunks', () => {
  const [{ hunks }] = parsePatch(PATCH);

  test('applies a hunk', () => {
    expect(applyHunks('#include <a>\n\nint main() {}\n', hunks, 'a')).toBe(
      '#include <a>\n#include <b>\n\nint main() {}\n',
    );
  });

  test('finds a hunk that moved', () => {
    expect(
      applyHunks('// x\n// y\n#include <a>\n\nint main() {}\n', hunks, 'a'),
    ).toBe('// x\n// y\n#include <a>\n#include <b>\n\nint main() {}\n');
  });

  test('leaves sources that already carry the change alone', () => {
    const patched = '#include <a>\n#include <b>\n\nint main() {}\n';
    expect(applyHunks(patched, hunks, 'a')).toBe(patched);
  });

  test('ignores CRLF in the patch and keeps CRLF in the source', () => {
    const [{ hunks: crlfHunks }] = parsePatch(PATCH.replace(/\n/gu, '\r\n'));
    expect(
      applyHunks('#include <a>\r\n\r\nint main() {}\r\n', crlfHunks, 'a'),
    ).toBe('#include <a>\r\n#include <b>\r\n\r\nint main() {}\r\n');
  });

  test('rejects sources it does not match', () => {
    expect(() => applyHunks('int main() { return 1; }\n', hunks, 'a')).toThrow(
      'a: hunk at line 1 does not apply',
    );
  });
});

describe('the shipped patches', () => {
  const root = path.resolve(import.meta.dirname, '../../..');

  test.each([
    ['react-native-worklets', 'modules/worklets/desktop/patches'],
    ['react-native-reanimated', 'modules/reanimated/desktop/patches'],
  ])('apply to the installed %s', (name, patches) => {
    const source = path.join(root, 'node_modules', name, 'Common', 'cpp');
    for (const patchFile of fs.readdirSync(path.join(root, patches))) {
      const text = fs.readFileSync(path.join(root, patches, patchFile), 'utf8');
      for (const file of parsePatch(text)) {
        const original = fs.readFileSync(path.join(source, file.path), 'utf8');
        expect(() => applyHunks(original, file.hunks, file.path)).not.toThrow();
      }
    }
  });

  test('worklets patch wires makeSecondaryRuntime and guards Hermes includes', () => {
    const source = path.join(
      root,
      'node_modules/react-native-worklets/Common/cpp',
    );
    const patchPath = path.join(
      root,
      'modules/worklets/desktop/patches/react-native-worklets-0.13.0.patch',
    );
    const files = new Map(
      parsePatch(fs.readFileSync(patchPath, 'utf8')).map(file => [
        file.path,
        applyHunks(
          fs.readFileSync(path.join(source, file.path), 'utf8'),
          file.hunks,
          file.path,
        ),
      ]),
    );

    const workletRuntime = files.get(
      'worklets/WorkletRuntime/WorkletRuntime.cpp',
    );
    expect(workletRuntime).toContain('rngpui::activeJsEngine()');
    expect(workletRuntime).toContain('engine.makeSecondaryRuntime');
    expect(workletRuntime).toContain('#if WORKLETS_USE_HERMES');

    for (const rel of [
      'worklets/WorkletRuntime/HermesProfiling.cpp',
      'worklets/WorkletRuntime/WorkletHermesRuntime.h',
      'worklets/WorkletRuntime/WorkletHermesRuntime.cpp',
    ]) {
      expect(files.get(rel)).toContain('#if WORKLETS_USE_HERMES');
    }

    expect(files.get('worklets/SharedItems/UnpackerLoader.h')).toContain(
      'evalWithSourceMap.isObject()',
    );
    expect(
      files.get('worklets/WorkletRuntime/WorkletRuntimeDecorator.cpp'),
    ).toContain('rt.queueMicrotask');
  });

  test('reanimated patch routes handleRawEvent flush through maybeFlushUIUpdatesQueueFunction', () => {
    const source = path.join(
      root,
      'node_modules/react-native-reanimated/Common/cpp',
    );
    const patchPath = path.join(
      root,
      'modules/reanimated/desktop/patches/react-native-reanimated-4.7.1.patch',
    );
    const files = new Map(
      parsePatch(fs.readFileSync(patchPath, 'utf8')).map(file => [
        file.path,
        applyHunks(
          fs.readFileSync(path.join(source, file.path), 'utf8'),
          file.hunks,
          file.path,
        ),
      ]),
    );

    const proxyHeader = files.get(
      'reanimated/NativeModules/ReanimatedModuleProxy.h',
    );
    const proxySource = files.get(
      'reanimated/NativeModules/ReanimatedModuleProxy.cpp',
    );
    expect(proxyHeader).toContain(
      'MaybeFlushUIUpdatesQueueFunction maybeFlushUIUpdatesQueueFunction_;',
    );
    expect(proxySource).toContain(
      'maybeFlushUIUpdatesQueueFunction_(platformDepMethodsHolder.maybeFlushUIUpdatesQueueFunction)',
    );
    expect(proxySource).toContain('if (maybeFlushUIUpdatesQueueFunction_) {');
    expect(proxySource).toContain('maybeFlushUIUpdatesQueueFunction_();');
  });
});
