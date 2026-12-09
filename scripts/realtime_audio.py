#!/usr/bin/env python3
"""Realtime audio playback helper for Grain.

Uses librosa + numpy for loading/analysis and sounddevice for realtime output.
Usage:
  python3 scripts/realtime_audio.py path/to/audio.wav
"""
import sys
import numpy as np
import librosa

def main():
    if len(sys.argv) < 2:
        print("usage: realtime_audio.py <audio-file>")
        return 2
    path = sys.argv[1]
    y, sr = librosa.load(path, sr=None, mono=False)
    if y.ndim == 1:
        y = np.stack([y, y], axis=0)
    # normalize for safe realtime playback
    peak = float(np.max(np.abs(y))) or 1.0
    y = (y / peak).astype(np.float32)
    print(f"loaded {path} sr={sr} shape={y.shape} peak={peak:.4f}")
    try:
        import sounddevice as sd
    except Exception as e:
        print("sounddevice unavailable:", e)
        print("numpy/librosa decode OK; install sounddevice for realtime playback.")
        return 1
    # sounddevice expects frames x channels
    sd.play(y.T, sr)
    sd.wait()
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
