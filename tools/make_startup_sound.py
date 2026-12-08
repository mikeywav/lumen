"""
Erzeugt den lumen-Startsound (assets/startup.wav), passend zum Intro "Erwachen".

Zeitplan (Sekunden), synchron zur Animation in src/ui.rs (intro_*):
  0.15  Lichtpunkt erscheint        -> leises, hohes Funkeln
  0.30  Licht verdichtet sich       -> aufsteigender, gefilterter Luftzug ("Einatmen")
  1.25  Kugel zündet                -> Glocke + weicher Sub-Puls + Hall, Pad setzt ein
  1.60  L U M E N, je 0.18 s        -> fünf gezupfte Töne, aufsteigend (A-Dur-Pentatonik)
  2.55  Geräte verbunden            -> heller Doppel-Chime
  2.95  Kugel fliegt in die Leiste  -> sanfter, fallender Luftzug, Pad klingt aus

Benötigt: numpy, scipy.   Aufruf:  python tools/make_startup_sound.py
"""
import numpy as np
from scipy.signal import butter, sosfilt, fftconvolve
from scipy.io import wavfile
from pathlib import Path

SR = 44100
DUR = 4.2
N = int(SR * DUR)
t = np.arange(N) / SR
rng = np.random.default_rng(7)
L = np.zeros(N)
R = np.zeros(N)


def env(start, attack, hold, release, shape=2.0):
    """Hüllkurve: Anstieg, Halten, exponentielles Ausklingen."""
    e = np.zeros(N)
    a0, a1 = int(start * SR), int((start + attack) * SR)
    h1 = int((start + attack + hold) * SR)
    if a1 > a0:
        e[a0:a1] = np.linspace(0, 1, a1 - a0) ** shape
    e[a1:h1] = 1.0
    tail = np.arange(N - h1) / SR
    e[h1:] = np.exp(-tail / max(release, 1e-3))
    e[:a0] = 0
    return e


def add(sig, pan=0.0, gain=1.0):
    """pan -1 (links) .. +1 (rechts), gleichmäßige Lautstärke."""
    global L, R
    a = (pan + 1) * np.pi / 4
    L += sig * np.cos(a) * gain
    R += sig * np.sin(a) * gain


def bandpass(x, lo, hi, order=2):
    return sosfilt(butter(order, [lo, hi], btype="band", fs=SR, output="sos"), x)


def lowpass(x, f, order=2):
    return sosfilt(butter(order, f, btype="low", fs=SR, output="sos"), x)


# 1) Funkeln, wenn der Lichtpunkt erscheint
for i, (f, d) in enumerate([(3520.0, 0.0), (5274.0, 0.04)]):
    e = env(0.15 + d, 0.003, 0.0, 0.18)
    add(np.sin(2 * np.pi * f * t) * e, pan=-0.3 + 0.6 * i, gain=0.06)

# 2) Einatmen: Rauschen mit steigendem Filter + gleitender Ton bis zur Zündung
noise = rng.standard_normal(N)
inhale = np.zeros(N)
seg = [(0.30, 1.25)]
for s, e_ in seg:
    a, b = int(s * SR), int(e_ * SR)
    chunk = noise[a:b]
    # Filter in kleinen Stücken öffnen (Sweep 300 Hz -> 6 kHz)
    out = np.zeros_like(chunk)
    steps = 24
    for k in range(steps):
        i0, i1 = k * len(chunk) // steps, (k + 1) * len(chunk) // steps
        fc = 300 * (20 ** (k / (steps - 1)))
        out[i0:i1] = bandpass(chunk, fc * 0.6, min(fc * 1.6, SR / 2 - 100))[i0:i1]
    ramp = np.linspace(0, 1, len(chunk)) ** 2.4
    inhale[a:b] = out * ramp
add(inhale, pan=0.0, gain=0.22)
glide_f = np.where(t < 1.25, 110 * 2 ** ((np.clip(t, 0.3, 1.25) - 0.3) / 0.95), 220)
glide = np.sin(2 * np.pi * np.cumsum(glide_f) / SR) * env(0.3, 0.9, 0.0, 0.05, 3.0) * (t < 1.27)
add(glide, gain=0.07)

# 3) Zündung: FM-Glocke, Sub-Puls, Obertöne
T0 = 1.25
tb = np.clip(t - T0, 0, None)
on = (t >= T0).astype(float)
for f, ratio, idx, dec, pan, g in [
    (880.0, 3.5, 2.2, 1.9, -0.25, 0.22),
    (1318.5, 2.0, 1.4, 1.4, 0.3, 0.12),
    (1760.0, 4.0, 1.0, 0.9, 0.0, 0.06),
]:
    mod = np.sin(2 * np.pi * f * ratio * tb) * idx * np.exp(-tb / (dec * 0.35))
    bell = np.sin(2 * np.pi * f * tb + mod) * np.exp(-tb / dec) * on
    add(bell, pan=pan, gain=g)
sub = np.sin(2 * np.pi * 55 * tb + 2.5 * np.exp(-tb / 0.05)) * np.exp(-tb / 0.45) * on
add(lowpass(sub, 180), gain=0.42)

# 4) Pad: A-Dur 9, leicht verstimmt, setzt mit der Zündung ein
pad = np.zeros(N)
for f in [110.0, 164.81, 246.94, 277.18, 415.30, 493.88]:
    for det in (-0.12, 0.0, 0.11):
        ff = f * 2 ** (det / 12)
        ph = rng.uniform(0, 2 * np.pi)
        pad += np.sin(2 * np.pi * ff * t + ph) + 0.25 * np.sin(4 * np.pi * ff * t + ph)
pad = lowpass(pad, 2200) * env(T0, 0.55, 1.35, 0.9, 1.5)
padL = pad * (1 + 0.15 * np.sin(2 * np.pi * 0.31 * t))
padR = pad * (1 + 0.15 * np.sin(2 * np.pi * 0.31 * t + np.pi))
L += padL * 0.028
R += padR * 0.028

# 5) L U M E N: fünf gezupfte Töne (Karplus-ähnlich, weich)
notes = [659.25, 880.0, 987.77, 1108.73, 1318.51]
for i, f in enumerate(notes):
    st = 1.60 + i * 0.18
    tp = np.clip(t - st, 0, None)
    pl = (np.sin(2 * np.pi * f * tp) + 0.35 * np.sin(4 * np.pi * f * tp) * np.exp(-tp / 0.08))
    pl *= np.exp(-tp / 0.55) * (t >= st) * np.minimum(tp / 0.004, 1)
    add(pl, pan=-0.6 + 0.3 * i, gain=0.11)

# 6) Geräte verbunden: heller Doppel-Chime
for i, (f, st) in enumerate([(1760.0, 2.55), (2217.46, 2.63)]):
    tp = np.clip(t - st, 0, None)
    ch = np.sin(2 * np.pi * f * tp) * np.exp(-tp / 0.35) * (t >= st)
    add(ch, pan=0.35 - 0.7 * i, gain=0.07)

# 7) Kugel fliegt an ihren Platz: fallender Luftzug
a, b = int(2.95 * SR), int(3.7 * SR)
chunk = noise[a:b] * 0.8
out = np.zeros_like(chunk)
steps = 20
for k in range(steps):
    i0, i1 = k * len(chunk) // steps, (k + 1) * len(chunk) // steps
    fc = 5000 * (0.06 ** (k / (steps - 1)))
    out[i0:i1] = bandpass(chunk, max(fc * 0.6, 60), fc * 1.5)[i0:i1]
shape = np.sin(np.linspace(0, np.pi, len(chunk))) ** 1.5
whoosh = np.zeros(N)
whoosh[a:b] = out * shape
add(whoosh, pan=-0.4, gain=0.16)

# Hall: synthetische Impulsantwort (dunkler werdendes, abklingendes Rauschen)
ir_len = int(2.2 * SR)
it = np.arange(ir_len) / SR
irL = rng.standard_normal(ir_len) * np.exp(-it / 0.55)
irR = rng.standard_normal(ir_len) * np.exp(-it / 0.55)
irL, irR = lowpass(irL, 5000), lowpass(irR, 5000)
irL /= np.sqrt((irL ** 2).sum())
irR /= np.sqrt((irR ** 2).sum())
wetL = fftconvolve(L, irL)[:N]
wetR = fftconvolve(R, irR)[:N]
outL = L * 0.78 + wetL * 0.34
outR = R * 0.78 + wetR * 0.34

# Master: sanftes Ausblenden, Hochpass gegen Rumpeln, -3 dBFS Spitze
fade = np.ones(N)
fl = int(0.6 * SR)
fade[-fl:] = np.linspace(1, 0, fl) ** 2
stereo = np.stack([outL, outR], axis=1) * fade[:, None]
stereo = sosfilt(butter(2, 28, btype="high", fs=SR, output="sos"), stereo, axis=0)
stereo /= np.abs(stereo).max()
stereo *= 10 ** (-3 / 20)

out_path = Path(__file__).resolve().parent.parent / "assets" / "startup.wav"
wavfile.write(out_path, SR, (stereo * 32767).astype(np.int16))
print(f"geschrieben: {out_path} ({out_path.stat().st_size // 1024} KB, {DUR} s)")
