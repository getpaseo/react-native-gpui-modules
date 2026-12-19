import React, { useEffect, useState } from 'react';
import { ScrollView, StyleSheet, Text } from 'react-native';
import audioCapture from '@react-native-gpui/audio-capture';

// 640 samples of 16-bit PCM, base64 encoded.
const CHUNK_CHARACTERS = 1708;

const REJECTIONS = [
  'E_AUDIO_CAPTURE_PERMISSION_DENIED',
  'E_AUDIO_CAPTURE_NO_INPUT_DEVICE',
  'E_AUDIO_CAPTURE_FAILED',
];

function firstChunk(timeout = 5000) {
  return new Promise<{ data: string; level: number }>((resolve, reject) => {
    let data: string | undefined;
    const timer = setTimeout(() => {
      done();
      reject(new Error('TIMEOUT waiting for a chunk'));
    }, timeout);
    const chunks = audioCapture.onMicrophoneData(event => {
      data = event.data;
    });
    const levels = audioCapture.onInputVolumeLevelData(event => {
      if (data === undefined) return;
      done();
      resolve({ data, level: event.data });
    });
    function done() {
      clearTimeout(timer);
      chunks.remove();
      levels.remove();
    }
  });
}

const rejection = (error: unknown) => (error as { code?: string }).code;

/**
 * Exercises the audio-capture module and prints one line per claim. A machine
 * with a microphone must deliver well-formed chunks; one without must refuse to
 * start with one of the documented codes. Either way stopping and starting
 * again must work.
 */
export function AudioCaptureFixture() {
  const [lines, setLines] = useState<Array<string>>([]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      const out: Array<string> = [];
      const record = (line: string) => {
        out.push(line);
        if (!cancelled) setLines([...out]);
      };

      const permission = await audioCapture.getPermission();
      record(
        `permission ${
          ['granted', 'denied', 'undetermined'].includes(permission)
            ? 'ok'
            : `BAD ${permission}`
        }`,
      );

      await audioCapture.stop();
      record('stopWhileStopped ok');

      for (const round of ['start', 'restart']) {
        const chunk = firstChunk();
        chunk.catch(() => undefined);
        const started = await audioCapture.start().then(
          () => true,
          (error: unknown) => {
            const code = rejection(error);
            record(
              `${round} ${REJECTIONS.includes(code ?? '') ? 'ok' : 'BAD'} ${code}`,
            );
            return false;
          },
        );
        if (started) {
          await audioCapture.start();
          const { data, level } = await chunk;
          record(
            `${round} ${
              data.length === CHUNK_CHARACTERS && level >= 0 && level <= 1
                ? 'ok'
                : 'BAD'
            } chunk`,
          );
        }
        await audioCapture.stop();
        record(`${round}Stopped ok`);
      }
    })().catch(error => {
      if (!cancelled)
        setLines(current => [...current, `FAILED ${(error as Error).message}`]);
    });
    return () => {
      cancelled = true;
      audioCapture.stop();
    };
  }, []);

  return (
    <ScrollView contentContainerStyle={styles.content} style={styles.root}>
      <Text testID="audio-capture-title" style={styles.title}>
        Audio capture
      </Text>
      {lines.map(line => (
        <Text key={line} style={styles.line}>
          {line}
        </Text>
      ))}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: '#0f172a' },
  content: { padding: 24, gap: 6 },
  title: { color: '#f8fafc', fontSize: 22, fontWeight: '600', marginBottom: 8 },
  line: { color: '#94a3b8', fontSize: 13, fontFamily: 'Courier' },
});
