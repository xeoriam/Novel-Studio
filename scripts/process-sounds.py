#!/usr/bin/env python3
"""v1.2.0 sound refresh: re-cut + gentle mastering of the SAME source
recording (WWS Typewriter.ogg, Erika 5, Work With Sounds / Konrad
Gutkowski, CC BY 4.0, https://commons.wikimedia.org/wiki/File:WWS_Typewriter.ogg).

No synthesis, no new source. Processing per clip:
  mono mix -> high-pass (low-cut desk rumble) -> mild spectral denoise
  (noise profile from a quiet passage of the same recording) ->
  soft attack / fade-out -> RMS loudness unification with a peak cap.

return.wav is re-cut to the clean carriage-return slide only
(20.50-21.24s of the source, 0.74s); the v1.1.0 cut ran 1.30s and
included a following key strike + handling noise, which read as
"too noisy". The other 8 clips keep their v1.1.0 source positions
(located by cross-correlation) and durations.

Usage:  python3 scripts/process-sounds.py /path/to/WWS_Typewriter.ogg
Requires: ffmpeg on PATH, numpy + scipy. Output: assets/sounds/*.wav
(mono 44.1kHz/16-bit). The source .ogg is NOT bundled (licence +
attribution in LICENSE-NOTICE.md).
"""
import subprocess
import sys
import wave
from pathlib import Path

import numpy as np
from scipy import signal

SR = 44100
# name: (source_start_s, duration_s, highpass_hz, target_rms)
CLIPS = {
    "key-1": (4.38, 0.20, 150, 0.045),
    "key-2": (4.78, 0.20, 150, 0.045),
    "key-3": (8.18, 0.20, 150, 0.045),
    "key-4": (11.08, 0.20, 150, 0.045),
    "key-5": (13.98, 0.20, 150, 0.045),
    "key-6": (17.88, 0.20, 150, 0.045),
    "space": (13.93, 0.22, 150, 0.038),
    "backspace": (4.08, 0.18, 150, 0.042),
    "return": (20.50, 0.74, 220, 0.040),
}
PEAK_CAP = 0.75
NOISE_SPAN = (19.0, 20.4)  # quiet passage of the same recording


def decode_mono(path: str) -> np.ndarray:
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-ar", str(SR),
         "-f", "s16le", "-"],
        check=True, capture_output=True).stdout
    return np.frombuffer(raw, dtype=np.int16).astype(np.float64) / 32768.0


def spectral_denoise(x: np.ndarray, noise: np.ndarray) -> np.ndarray:
    """Mild spectral gate: attenuate bins near the noise floor by at
    most ~5dB (floor 0.55), so mechanical transients stay intact."""
    f, t, z = signal.stft(x, SR, nperseg=1024)
    _, _, zn = signal.stft(noise, SR, nperseg=1024)
    profile = np.median(np.abs(zn), axis=1, keepdims=True)
    mag = np.abs(z)
    gain = np.clip(1.0 - 0.7 * profile / np.maximum(mag, 1e-9), 0.55, 1.0)
    gain = signal.medfilt(gain, kernel_size=(1, 3))
    _, y = signal.istft(z * gain, SR, nperseg=1024)
    return y[: len(x)] if len(y) >= len(x) else np.pad(y, (0, len(x) - len(y)))


def fade(x: np.ndarray, fade_in_s: float, fade_out_s: float) -> np.ndarray:
    y = x.copy()
    ni, no = int(fade_in_s * SR), int(fade_out_s * SR)
    if ni > 0:
        y[:ni] *= 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, ni))
    if no > 0:
        y[-no:] *= 0.5 + 0.5 * np.cos(np.linspace(0, np.pi, no))
    return y


def soft_cap(x: np.ndarray, cap: float = PEAK_CAP) -> np.ndarray:
    """Soft-knee peak tame above 0.6*cap; identity below (no added
    harmonics in the normal range, just no harsh clipped peaks)."""
    knee = 0.6 * cap
    ax = np.abs(x)
    over = ax > knee
    y = x.copy()
    y[over] = np.sign(x[over]) * (
        knee + (cap - knee) * np.tanh((ax[over] - knee) / (cap - knee)))
    return y


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    src = decode_mono(sys.argv[1])
    noise = src[int(NOISE_SPAN[0] * SR): int(NOISE_SPAN[1] * SR)]
    out_dir = Path(__file__).resolve().parent.parent / "assets" / "sounds"
    out_dir.mkdir(parents=True, exist_ok=True)
    for name, (start, dur, hp, target_rms) in CLIPS.items():
        seg = src[int(start * SR): int((start + dur) * SR)].copy()
        sos = signal.butter(2, hp, btype="highpass", fs=SR, output="sos")
        seg = signal.sosfilt(sos, seg)
        # gentle clarity lift: +~1dB above ~3kHz, no harshness boost
        lp = signal.sosfilt(signal.butter(1, 3000, btype="lowpass",
                                           fs=SR, output="sos"), seg)
        seg = seg + 0.12 * (seg - lp)
        seg = spectral_denoise(seg, signal.sosfilt(sos, noise))
        seg = fade(seg, 0.015 if name == "return" else 0.002,
                   0.09 if name == "return" else 0.035)
        rms = float(np.sqrt((seg ** 2).mean())) or 1.0
        seg = soft_cap(seg * (target_rms / rms))
        pcm = np.clip(seg * 32767, -32768, 32767).astype(np.int16)
        path = out_dir / f"{name}.wav"
        with wave.open(str(path), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes(pcm.tobytes())
        print(f"{name}.wav dur={len(seg)/SR:.2f}s peak={np.abs(seg).max():.3f} "
              f"rms={np.sqrt((seg**2).mean()):.4f} src@{start}s hp={hp}Hz")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
