import type { TurboModule, CodegenTypes } from 'react-native';
import { TurboModuleRegistry } from 'react-native';

export type MicrophoneDataEvent = {
  /** Base64 of 16 kHz mono signed 16-bit little-endian PCM. */
  data: string;
};

export type InputVolumeLevelEvent = {
  /** Loudness of the chunk that `onMicrophoneData` just delivered, 0 to 1. */
  data: number;
};

export type CaptureErrorEvent = {
  code: string;
  message: string;
};

export interface Spec extends TurboModule {
  getPermission(): Promise<string>;
  requestPermission(): Promise<string>;
  start(): Promise<void>;
  stop(): Promise<void>;
  readonly onMicrophoneData: CodegenTypes.EventEmitter<MicrophoneDataEvent>;
  readonly onInputVolumeLevelData: CodegenTypes.EventEmitter<InputVolumeLevelEvent>;
  readonly onCaptureError: CodegenTypes.EventEmitter<CaptureErrorEvent>;
}

export default TurboModuleRegistry.getEnforcing<Spec>('RNGpuiAudioCapture');
