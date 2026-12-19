import NativeAudioCapture, {
  type CaptureErrorEvent,
  type InputVolumeLevelEvent,
  type MicrophoneDataEvent,
} from './NativeAudioCapture';

export type { CaptureErrorEvent, InputVolumeLevelEvent, MicrophoneDataEvent };

/**
 * `undetermined` means the system has not asked yet; {@link requestPermission}
 * asks. Linux and Windows have no per-app prompt and always report `granted`.
 */
export type Permission = 'granted' | 'denied' | 'undetermined';

/**
 * The `code` of the error that {@link start} rejects with and that
 * `onCaptureError` reports.
 */
export type CaptureErrorCode =
  | 'E_AUDIO_CAPTURE_PERMISSION_DENIED'
  | 'E_AUDIO_CAPTURE_NO_INPUT_DEVICE'
  | 'E_AUDIO_CAPTURE_FAILED';

export type Subscription = { remove: () => void };

export async function getPermission(): Promise<Permission> {
  return (await NativeAudioCapture.getPermission()) as Permission;
}

/** Asks the user once; later calls report the answer. */
export async function requestPermission(): Promise<Permission> {
  return (await NativeAudioCapture.requestPermission()) as Permission;
}

/**
 * Opens the default input device and starts delivering `onMicrophoneData` and
 * `onInputVolumeLevelData`. Resolves once the device is running, and rejects
 * with a {@link CaptureErrorCode} when it cannot be opened. Starting while
 * capturing does nothing.
 */
export function start(): Promise<void> {
  return NativeAudioCapture.start();
}

/** Closes the device. Stopping while stopped does nothing. */
export function stop(): Promise<void> {
  return NativeAudioCapture.stop();
}

/** Chunks of 16 kHz mono PCM16 little-endian audio, base64 encoded. */
export function onMicrophoneData(
  listener: (event: MicrophoneDataEvent) => void,
): Subscription {
  return NativeAudioCapture.onMicrophoneData(listener);
}

/** The loudness of each chunk, 0 to 1, delivered right after the chunk. */
export function onInputVolumeLevelData(
  listener: (event: InputVolumeLevelEvent) => void,
): Subscription {
  return NativeAudioCapture.onInputVolumeLevelData(listener);
}

/**
 * The device failed while capturing, for example it was unplugged. Capture has
 * stopped; call {@link start} to try again.
 */
export function onCaptureError(
  listener: (event: CaptureErrorEvent) => void,
): Subscription {
  return NativeAudioCapture.onCaptureError(listener);
}

export default {
  getPermission,
  requestPermission,
  start,
  stop,
  onMicrophoneData,
  onInputVolumeLevelData,
  onCaptureError,
};
