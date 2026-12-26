"""Sound for a film, made from the same script that made the picture.

The engine hands over a timeline: how hard the wind blows at every moment, when
letters land, when the hat lifts, every footfall. Nothing here is a recording.
"""
import wave

import numpy as np

SR = 48000
D = 146.83  # D3. Everything is in D major pentatonic, so no note can clash.
SCALE = [0, 2, 4, 7, 9]


def note(step):
    return D * 2 ** ((SCALE[step % 5] + 12 * (step // 5)) / 12)


class Mix:
    def __init__(self, seconds):
        self.n = int((seconds + 0.02) * SR)
        self.dry = np.zeros((2, self.n))
        self.wet = np.zeros((2, self.n))
        self.rng = np.random.default_rng(11)

    def add(self, at, sound, pan=0.0, gain=1.0, room=0.3):
        i = int(at * SR)
        if i >= self.n or i < 0:
            return
        sound = sound[: self.n - i] * gain
        sides = np.array([[np.cos((pan + 1) * np.pi / 4)], [np.sin((pan + 1) * np.pi / 4)]]) * sound
        self.dry[:, i:i + len(sound)] += sides
        self.wet[:, i:i + len(sound)] += sides * room

    def band(self, low, high):
        """Steady noise between two frequencies, different in each ear."""
        spectrum = np.fft.rfft(self.rng.standard_normal((2, self.n)))
        f = np.fft.rfftfreq(self.n, 1 / SR)
        shape = 1 / (1 + (low / np.maximum(f, 1)) ** 4) / (1 + (f / high) ** 4) / np.sqrt(np.maximum(f, 20))
        out = np.fft.irfft(spectrum * shape, self.n)
        return out / out.std()


def pluck(freq, seconds=2.2, bright=1.0):  # a thumb piano tine
    t = np.arange(int(seconds * SR)) / SR
    body = np.sin(2 * np.pi * freq * t) * np.exp(-3.1 * t) + 0.28 * np.sin(4 * np.pi * freq * t) * np.exp(-5.5 * t)
    tine = 0.13 * bright * np.sin(2 * np.pi * freq * 5.4 * t) * np.exp(-17 * t)
    return (body + tine) * np.minimum(1, t / 0.004) * np.minimum(1, (seconds - t) / 0.05)


def pad(steps, seconds, swell=1.2):
    t = np.arange(int(seconds * SR)) / SR
    out = sum(np.sin(2 * np.pi * note(s) * d * t + s) for s in steps for d in (0.997, 1.0, 1.0035))
    return out / len(steps) / 3 * np.minimum(1, t / swell) * np.minimum(1, (seconds - t) / swell)


def tap(rng, tone=150):  # one soft foot on turf
    t = np.arange(int(0.09 * SR)) / SR
    return (np.sin(2 * np.pi * tone * t * (1 - 2 * t)) + 0.35 * rng.standard_normal(len(t))) * np.exp(-55 * t)


def compose(score, path):
    mix, rng = Mix(score["dur"]), np.random.default_rng(5)
    clock = np.arange(mix.n) / SR
    wind = np.interp(clock, np.arange(len(score["wind"])) / score["rate"], score["wind"])
    slow = np.interp(clock, np.arange(0, score["dur"] + 1, 0.35), rng.uniform(0.75, 1.15, int((score["dur"] + 1) / 0.35) + 1))
    air = wind * slow
    bed = (mix.band(110, 280) * 0.024 * air ** 1.3 + mix.band(260, 800) * 0.027 * air ** 1.8 + mix.band(800, 2200) * 0.011 * air ** 2.4
           + mix.band(2500, 7000) * 0.007 * air ** 2 * (0.7 + 0.3 * np.sin(clock * 9 + 2 * np.sin(clock * 3.1)))  # leaves
           + mix.band(150, 900) * 0.010 * (0.55 + 0.45 * np.sin(clock * 2 * np.pi / 6.4 - 1)))  # the sea
    mix.dry += bed

    for shot in score["shots"]:
        a, e, end = shot["start"], shot["events"], shot["start"] + shot["dur"]
        if "chase" not in e:
            mix.add(a, pad([0, 2, 6] if "startle" not in e else [4, 5, 7], shot["dur"] + 0.4), gain=0.055, room=0.5)
        if "title" in e:
            for i, _ in enumerate(shot["letters"]):
                mix.add(a + e["title"] + 0.18 + i * 0.1, pluck(note([5, 7, 9, 9, 10, 9, 12][i % 7])), pan=-0.5 + i * 0.1, gain=0.12)
            for k, s in enumerate([5, 9, 7, 10, 8]):
                mix.add(a + 2.6 + k * 0.48, pluck(note(s)), pan=0.2 * (-1) ** k, gain=0.075)
        if "startle" in e:
            for k, s in enumerate([5, 7, 4]):
                mix.add(a + 0.1 + k * 0.48, pluck(note(s)), gain=0.07)
            for k in range(8):  # off it goes
                mix.add(a + e["lift"] + k * 0.062, pluck(note(6 + k), 1.2), pan=0.2 - k * 0.12, gain=0.05 + 0.006 * k)
            mix.add(a + e["startle"] + 0.16, pluck(note(12), 0.5, 1.6), gain=0.12, room=0.15)
            mix.add(a + e["startle"] + 0.27, pluck(note(14), 0.7, 1.6), gain=0.13, room=0.2)
            for k, s in enumerate([9, 8, 6]):
                mix.add(a + e.get("watch", 2.9) + 0.15 + k * 0.4, pluck(note(s)), pan=-0.3, gain=0.08)
        if "chase" in e:
            leap, beat, k = e["leap"], 0.15, 0
            while k * beat < leap - 0.12:
                s = [5, 7, 9, 7, 10, 9, 7, 9, 4, 7, 8, 7, 9, 8, 7, 8][k % 16]
                mix.add(a + k * beat, pluck(note(s), 0.9), pan=0.35 * np.sin(k * 0.9), gain=0.07 + 0.03 * (k % 4 == 0), room=0.18)
                if k % 4 == 0:
                    mix.add(a + k * beat, pluck(note([0, 0, 3, 2][(k // 16 + k // 8) % 4]), 1.4, 0.3), gain=0.13, room=0.15)
                k += 1
            for step in shot["steps"]:
                mix.add(a + step, tap(rng, 130 + 50 * rng.random()), pan=0.15, gain=0.055, room=0.1)
            for j in range(7):  # up we go
                mix.add(a + leap - 0.02 + j * 0.055, pluck(note(7 + j), 0.8), gain=0.075)
            for s, p in ((5, -0.4), (9, 0.4), (12, 0), (15, 0.2)):  # got it
                mix.add(a + leap + 0.44, pluck(note(s), 3), pan=p, gain=0.12, room=0.5)
            mix.add(a + leap + 0.95, tap(rng, 90), gain=0.14)
            mix.add(a + leap + 0.44, pad([0, 2, 5, 7], end - a - leap), gain=0.075, room=0.5)
            if "wear" in e:
                for j, s in enumerate([9, 10, 12, 10]):
                    mix.add(a + e["wear"] + 0.1 + j * 0.3, pluck(note(s), 2.6), pan=0.2 - 0.1 * j, gain=0.1, room=0.5)

    # One room for everything: a short, dark, decaying echo
    m = int(1.9 * SR)
    tail = mix.rng.standard_normal((2, m)) * np.exp(-3.6 * np.arange(m) / SR) * np.minimum(1, np.arange(m) / 600)
    size = 1 << int(np.ceil(np.log2(mix.n + m)))
    dark = 1 / (1 + (np.fft.rfftfreq(size, 1 / SR) / 3200) ** 2)
    echo = np.fft.irfft(np.fft.rfft(mix.wet, size) * np.fft.rfft(tail, size) * dark, size)[:, : mix.n]
    out = mix.dry + echo * 0.022
    out *= np.minimum(1, clock / 0.4) * np.minimum(1, np.maximum(0, score["dur"] - clock) / 0.7)
    out = np.tanh(out / np.abs(out).max() * 1.25) * 0.84
    with wave.open(str(path), "wb") as f:
        f.setnchannels(2), f.setsampwidth(2), f.setframerate(SR)
        f.writeframes((out.T * 32767).astype("<i2").tobytes())
