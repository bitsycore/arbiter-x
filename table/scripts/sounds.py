#!/usr/bin/env python3
"""Makes the client's sounds (table/assets/sounds/*.adp) from a CC0 pack by HaelDB.

    python3 ax.py table sounds FOLDER

The folder holds the WAV files of "UI Sounds" unpacked (#0.wav to #9.wav;
https://opengameart.org/content/ui-sounds-0, CC0). The pack itself is not kept in the
repository: only what SOUNDS names below, each as one small file. Needs ffmpeg.

A sound's file: its number of samples (4 bytes, little endian), then IMA ADPCM, 4 bits a
sample, low half of each byte first, one channel at RATE samples a second, the coder starting
from zero. The client reads it in table/src/sound.rs.
"""

import pathlib
import struct
import subprocess
import sys

RATE = 24000
# The longest a sound may be, in seconds.
LONGEST = 1.0

# name: the pack's file
SOUNDS = {
	"asked": "#2",
}

STEPS = [
	7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
	66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
	408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707,
	1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132,
	7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623,
	27086, 29794, 32767,
]
MOVES = [-1, -1, -1, -1, 2, 4, 6, 8]


def encode(samples):
	"""IMA ADPCM of 16-bit samples, the coder starting from zero."""
	value, index = 0, 0
	nibbles = []
	for sample in samples:
		step = STEPS[index]
		diff = sample - value
		nibble = 0
		if diff < 0:
			nibble = 8
			diff = -diff
		change = step >> 3
		if diff >= step:
			nibble |= 4
			diff -= step
			change += step
		if diff >= step >> 1:
			nibble |= 2
			diff -= step >> 1
			change += step >> 1
		if diff >= step >> 2:
			nibble |= 1
			change += step >> 2
		value = value - change if nibble & 8 else value + change
		value = max(-32768, min(32767, value))
		index = max(0, min(88, index + MOVES[nibble & 7]))
		nibbles.append(nibble)
	if len(nibbles) % 2:
		nibbles.append(0)
	packed = bytes(nibbles[i] | nibbles[i + 1] << 4 for i in range(0, len(nibbles), 2))
	return struct.pack("<I", len(samples)) + packed


def pcm(path):
	"""The file as 16-bit samples: one channel, the silence around it cut, a short fade out."""
	trim = "silenceremove=start_periods=1:start_threshold=-60dB"
	cut = f"areverse,{trim},areverse,{trim}"
	raw = subprocess.run(
		["ffmpeg", "-v", "error", "-i", str(path), "-af", cut, "-ac", "1", "-ar", str(RATE),
			"-t", str(LONGEST), "-f", "s16le", "-"],
		check=True, capture_output=True,
	).stdout
	samples = list(struct.unpack(f"<{len(raw) // 2}h", raw))
	fade = min(len(samples), RATE // 50)
	for at in range(fade):
		samples[-1 - at] = samples[-1 - at] * at // fade
	return samples


def main():
	if len(sys.argv) != 2:
		sys.exit(__doc__)
	pack = pathlib.Path(sys.argv[1])
	out = pathlib.Path(__file__).resolve().parent.parent / "assets" / "sounds"
	out.mkdir(parents=True, exist_ok=True)
	total = 0
	for name, file in SOUNDS.items():
		samples = pcm(pack / f"{file}.wav")
		data = encode(samples)
		(out / f"{name}.adp").write_bytes(data)
		total += len(data)
		print(f"{name:12} {len(samples) / RATE:5.2f} s {len(data):6} bytes  ({file})")
	print(f"{len(SOUNDS)} sounds, {total} bytes")


if __name__ == "__main__":
	main()
