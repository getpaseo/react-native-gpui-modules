import { afterAll, expect, test } from 'vitest';
import { expect as desktopExpect } from '@react-native-gpui/testing';
import { closeApp, launch } from './launch';

let app: Awaited<ReturnType<typeof launch>>;

afterAll(async () => {
  await closeApp();
});

test('the audio-capture module starts, delivers 16 kHz chunks or refuses cleanly, and restarts', async () => {
  app = await launch('GPUIAudioCaptureFixture');
  await desktopExpect(app.getByTestId('audio-capture-title')).toContainText(
    'Audio capture',
  );
  await desktopExpect(app.getByText('restartStopped ok')).toBeVisible(30000);
  const tree = JSON.stringify(await app.tree());
  for (const expected of [
    'permission ok',
    'stopWhileStopped ok',
    'startStopped ok',
  ]) {
    expect(tree).toContain(expected);
  }
  expect(tree).toMatch(/restart ok/);
  expect(tree).not.toContain('BAD');
  expect(tree).not.toContain('FAILED');
  expect(tree).not.toContain('TIMEOUT');
});
