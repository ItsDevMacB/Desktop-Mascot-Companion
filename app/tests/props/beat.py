"""Something like music, at a known tempo: beat.py FILE BEATS_PER_MINUTE

It lasts 64 beats, so it can be played over and over without missing one.
"""
import math
import random
import struct
import sys
import wave

RATE, BEATS = 48000, 64
NOTES = [55, 55, 65.4, 49]


def sample(t, beat):
    """The sound at second `t`, from -1 to 1: a drum, a bass, a cymbal and some chords."""
    since = t % beat
    since_half = t % (beat / 2)
    note = NOTES[int(t / beat // 4) % len(NOTES)]
    drum = math.sin(2 * math.pi * (45 * since + 9 * (1 - math.exp(-since * 30)))) * math.exp(-since * 9)
    bass = 0.35 * math.sin(2 * math.pi * note * t) * (0.4 + 0.6 * min(1, since_half / beat * 6))
    cymbal = 0.12 * random.uniform(-1, 1) * math.exp(-since_half * 60)
    chords = 0.12 * sum(math.sin(2 * math.pi * note * times * t) for times in (4, 5, 6))
    return math.tanh(1.3 * (0.8 * drum + bass + cymbal + chords))


def main(path, tempo):
    random.seed(1)
    beat = 60 / tempo
    values = (int(sample(n / RATE, beat) * 30000) for n in range(int(RATE * beat * BEATS)))
    with wave.open(path, "wb") as song:
        song.setnchannels(2)
        song.setsampwidth(2)
        song.setframerate(RATE)
        song.writeframes(b"".join(struct.pack("<hh", value, value) for value in values))


main(sys.argv[1], float(sys.argv[2]))
