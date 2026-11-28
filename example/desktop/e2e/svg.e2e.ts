import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import type { AddressInfo } from 'node:net';
import { PNG } from 'pngjs';
import { afterAll, expect, test } from 'vitest';
import {
  expect as desktopExpect,
  type DesktopApp,
} from '@react-native-gpui/testing';
import { closeApp, launch as start } from './launch';

let app: DesktopApp;

async function launch(
  module: string,
  scenario?: string,
  initialProps: Record<string, unknown> = {},
  options: { offscreen?: boolean } = {},
) {
  app = await start(module, scenario, initialProps, options);
  return app;
}

const afterAllServers: http.Server[] = [];

afterAll(async () => {
  await closeApp();
  for (const server of afterAllServers) server.close();
});

async function expectCaptureSmoke() {
  if (!app.captureSupported) return;
  expect((await app.screenshot()).length).toBeGreaterThan(1000);
}

const SERVED_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80" viewBox="0 0 120 80"><rect width="120" height="80" rx="12" fill="#152238"/><path d="M18 57 43 25l19 21 14-17 26 28" fill="none" stroke="#64d2ff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><circle cx="88" cy="25" r="6" fill="#ff6584"/></svg>';

test('SVG primitives, SvgXml and remote SvgUri render from an SVG response', async () => {
  const server = http.createServer((_request, response) => {
    response.setHeader('content-type', 'image/svg+xml');
    response.end(SERVED_SVG);
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  afterAllServers.push(server);
  const { port } = server.address() as AddressInfo;
  await launch('GPUISvgFixture', undefined, {
    uri: `http://127.0.0.1:${port}/svg`,
  });
  await desktopExpect(app.getByTestId('svg-title')).toBeVisible();
  await desktopExpect(app.getByTestId('svg-uri-status')).toContainText(
    'Remote SvgUri loaded',
  );
  const tree = JSON.stringify(await app.tree());
  expect(tree).toContain('React Native SVG');
  // The fixture declares every SVG at 180x120. A renderer that returns its
  // element without a box leaves it an unpositioned flow child, and an image with
  // no intrinsic size fills its parent — the SVGs then paint over the label
  // below them. Asserting the frame is what catches that; the test above only
  // proves something was painted.
  const uriImage = (await app.query('testID', 'svg-uri-image', true))[0];
  expect(uriImage?.frame?.width).toBe(180);
  expect(uriImage?.frame?.height).toBe(120);
  await expectCaptureSmoke();
});

test('a filtered SVG keeps its old image while a new colour is drawn, then shows the new one', async () => {
  await launch('GPUISvgFilterFixture');
  await desktopExpect(app.getByTestId('svg-recolor')).toBeVisible();
  // The centre of the square: red, blue, or the white background when nothing
  // is drawn.
  const centre = async () => {
    const image = PNG.sync.read(
      await app.getByTestId('svg-recolor').screenshot(),
    );
    const at = ((image.height >> 1) * image.width + (image.width >> 1)) * 4;
    const [red, green, blue] = [
      image.data[at],
      image.data[at + 1],
      image.data[at + 2],
    ];
    if (red > 200 && green > 200 && blue > 200) return 'blank';
    if (red > 200 && blue < 60) return 'red';
    if (blue > 200 && red < 60) return 'blue';
    return `other ${red},${green},${blue}`;
  };
  let seen = await centre();
  const deadline = Date.now() + 5000;
  while (seen !== 'red' && Date.now() < deadline) {
    await new Promise(resolve => setTimeout(resolve, 20));
    seen = await centre();
  }
  expect(seen).toBe('red');
  await app.getByTestId('svg-recolor-toggle').click();
  const states: Array<string> = [];
  const until = Date.now() + 5000;
  while (Date.now() < until) {
    states.push(await centre());
    if (states.at(-1) === 'blue') break;
    await new Promise(resolve => setTimeout(resolve, 5));
  }
  console.log('svg recolour states', JSON.stringify(states.slice(0, 40)));
  // Never blank in between: the old image stays until the new one is ready.
  expect(states).not.toContain('blank');
  expect(states.at(-1)).toBe('blue');
});

test('an SVG illustration with rotated cards and drop shadows looks like Chrome', async () => {
  const reference = PNG.sync.read(
    fs.readFileSync(
      path.join(__dirname, 'reference', 'chrome-illustration.png'),
    ),
  );
  await launch('GPUISvgFilterFixture');
  await desktopExpect(app.getByTestId('svg-filter')).toBeVisible();
  const count = (image: PNG, level: number) => {
    expect([image.width, image.height]).toEqual([
      reference.width,
      reference.height,
    ]);
    let different = 0;
    for (let i = 0; i < reference.width * reference.height; i += 1) {
      for (let channel = 0; channel < 3; channel += 1) {
        if (
          Math.abs(
            image.data[i * 4 + channel] - reference.data[i * 4 + channel],
          ) > level
        ) {
          different += 1;
          break;
        }
      }
    }
    return different;
  };
  await new Promise(resolve => setTimeout(resolve, 1000));
  const shot = await app.getByTestId('svg-filter').screenshot();
  fs.writeFileSync(
    process.env.SVG_FILTER_OUT ?? os.tmpdir() + '/svg-filter.png',
    shot,
  );
  const image = PNG.sync.read(shot);
  console.log(
    'svg illustration mismatches',
    JSON.stringify({ over2: count(image, 2), over8: count(image, 8) }),
  );
  expect(count(image, 8)).toBeLessThanOrEqual(300);
});

test('an SVG icon has the same antialiased edge and place as Chrome draws', async () => {
  // The references are what Chrome draws at a device scale of 2 on #f7f7f7: the
  // Material "star outline" at 16 CSS pixels, and the arrow-left icon at 15 CSS
  // pixels centred in a 20 pixel button, where Chrome snaps the icon to a whole
  // CSS pixel.
  const read = (name: string) =>
    PNG.sync.read(fs.readFileSync(path.join(__dirname, 'reference', name)));
  const cases: Array<[string, PNG]> = [
    ['svg-edge-fixed', read('chrome-star-16.png')],
    ['svg-edge-stretched', read('chrome-star-16.png')],
    ['svg-edge-centered', read('chrome-arrow-centered.png')],
    ['svg-edge-centered-stretched', read('chrome-arrow-centered.png')],
    ['svg-edge-search', read('chrome-search-15.png')],
    ['svg-edge-search-transform', read('chrome-search-transform.png')],
  ];
  await launch('GPUISvgEdgeFixture');
  const mismatches: Record<string, number> = {};
  for (const [testID, reference] of cases) {
    await desktopExpect(app.getByTestId(testID)).toBeVisible();
    const count = (image: PNG) => {
      expect([image.width, image.height]).toEqual([
        reference.width,
        reference.height,
      ]);
      let different = 0;
      for (let i = 0; i < reference.width * reference.height; i += 1) {
        for (let channel = 0; channel < 3; channel += 1) {
          if (
            Math.abs(
              image.data[i * 4 + channel] - reference.data[i * 4 + channel],
            ) > 2
          ) {
            different += 1;
            break;
          }
        }
      }
      return different;
    };
    // The icon paints a moment after its node exists.
    const deadline = Date.now() + 5000;
    let different = count(
      PNG.sync.read(await app.getByTestId(testID).screenshot()),
    );
    while (different > 20 && Date.now() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 150));
      different = count(
        PNG.sync.read(await app.getByTestId(testID).screenshot()),
      );
    }
    mismatches[testID] = different;
  }
  // Pixels more than two levels away from Chrome's.
  console.log('svg edge mismatches', JSON.stringify(mismatches));
  expect(Math.max(...Object.values(mismatches))).toBeLessThanOrEqual(8);
});

test('SVG linear and radial gradients paint stops, units, transforms, and focal/elliptical props', async () => {
  await launch('GPUISvgGradientFixture');
  await desktopExpect(app.getByTestId('svg-linear-scrim')).toBeVisible();

  const sample = async (testID: string, logicalWidth: number) => {
    const png = await app.getByTestId(testID).screenshot();
    const image = PNG.sync.read(png);
    const scale = image.width / logicalWidth;
    const at = (x: number, y: number) => {
      const o =
        (Math.floor(y * scale) * image.width + Math.floor(x * scale)) * 4;
      return [image.data[o], image.data[o + 1], image.data[o + 2]];
    };
    return { png, at };
  };

  // Large SVGs rasterise on a background thread; wait briefly for the scrim to paint.
  const deadline = Date.now() + 3000;
  let scrim = await sample('svg-linear-scrim', 120);
  while (scrim.at(116, 20)[0] > 40 && Date.now() < deadline) {
    await new Promise(resolve => setTimeout(resolve, 50));
    scrim = await sample('svg-linear-scrim', 120);
  }
  if (process.env.SVG_GRADIENT_OUT_DIR) {
    fs.mkdirSync(process.env.SVG_GRADIENT_OUT_DIR, { recursive: true });
    fs.writeFileSync(
      path.join(process.env.SVG_GRADIENT_OUT_DIR, 'scrim.png'),
      scrim.png,
    );
    fs.writeFileSync(
      path.join(process.env.SVG_GRADIENT_OUT_DIR, 'all.png'),
      await app.getByTestId('svg-gradient-root').screenshot(),
    );
  }

  const [scrimLeftR, scrimLeftG, scrimLeftB] = scrim.at(4, 20);
  const [scrimMidR] = scrim.at(60, 20);
  const [scrimRightR, scrimRightG, scrimRightB] = scrim.at(116, 20);
  expect(scrimLeftR).toBeGreaterThan(215);
  expect(scrimLeftG).toBeLessThan(85);
  expect(scrimLeftB).toBeLessThan(85);
  expect(scrimMidR).toBeGreaterThan(90);
  expect(scrimMidR).toBeLessThan(170);
  expect(scrimRightR).toBeLessThan(25);
  expect(scrimRightG).toBeLessThan(25);
  expect(scrimRightB).toBeLessThan(25);

  const userSpace = await sample('svg-linear-user-space', 100);
  expect(userSpace.at(10, 20)[0]).toBeGreaterThan(240);
  expect(userSpace.at(10, 20)[2]).toBeLessThan(15);
  expect(userSpace.at(50, 20)[0]).toBeGreaterThan(90);
  expect(userSpace.at(50, 20)[0]).toBeLessThan(170);
  expect(userSpace.at(50, 20)[2]).toBeGreaterThan(90);
  expect(userSpace.at(50, 20)[2]).toBeLessThan(170);
  expect(userSpace.at(90, 20)[2]).toBeGreaterThan(240);
  expect(userSpace.at(90, 20)[0]).toBeLessThan(15);

  const transformed = await sample('svg-linear-transform', 100);
  expect(transformed.at(50, 4)[1]).toBeGreaterThan(220);
  expect(transformed.at(50, 4)[2]).toBeLessThan(40);
  expect(transformed.at(50, 36)[2]).toBeGreaterThan(220);
  expect(transformed.at(50, 36)[1]).toBeLessThan(40);

  const stroked = await sample('svg-gradient-stroke', 100);
  expect(stroked.at(10, 20)[0]).toBeGreaterThan(220);
  expect(stroked.at(10, 20)[1]).toBeLessThan(35);
  expect(stroked.at(90, 20)[1]).toBeGreaterThan(220);
  expect(stroked.at(90, 20)[0]).toBeLessThan(35);
  expect(stroked.at(50, 20)[0]).toBeGreaterThan(240);

  const radial = await sample('svg-radial-r', 100);
  expect(radial.at(50, 50)[0]).toBeGreaterThan(240);
  expect(radial.at(50, 50)[1]).toBeGreaterThan(240);
  expect(radial.at(50, 50)[2]).toBeGreaterThan(240);
  expect(radial.at(15, 50)[0]).toBeLessThan(15);
  expect(radial.at(15, 50)[2]).toBeGreaterThan(240);

  const focal = await sample('svg-radial-focal', 100);
  expect(focal.at(25, 50)[0]).toBeGreaterThan(235);
  expect(focal.at(75, 50)[0]).toBeLessThan(120);

  const elliptical = await sample('svg-radial-elliptical', 100);
  expect(elliptical.at(25, 50)[0]).toBeGreaterThan(70);
  expect(elliptical.at(50, 25)[0]).toBeLessThan(10);
});
