"""The sound of the trailer: recordings only, each laid on what it belongs to. python mix.py <folder of sounds> <out.wav>
Times are seconds inside a scene, so a changed cut moves everything with it."""
import json, os, subprocess, sys
import numpy as np
from scipy.signal import butter, sosfiltfilt, fftconvolve
HERE = os.path.dirname(os.path.abspath(__file__)); D, OUT = sys.argv[1], sys.argv[2]; R = 48000
cut = json.load(open(os.path.join(HERE, 'cut.json'))); FPS = cut['fps']; START = {}; FIRST = {}; LONG = {}; at = 0
for name, first, n, melt in cut['scenes']: at -= melt; START[name] = at / FPS; FIRST[name] = first / FPS; LONG[name] = n / FPS; at += n
TOTAL = at / FPS; N = int(TOTAL * R) + R; music, effects = np.zeros((N, 2)), np.zeros((N, 2)); wet = np.zeros((N, 2)); have = {}
def when(scene, t): return START[scene] + t - FIRST[scene]
def load(f):
    if f not in have:
        p = next(q for q in (os.path.join(D, 'fx', f), os.path.join(D, 'music', f), os.path.join(D, 'foley', f)) if os.path.exists(q))
        have[f] = np.frombuffer(subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-i', p, '-ac', '2', '-ar', str(R), '-f', 'f32le', '-'], capture_output=True, check=True).stdout, np.float32).reshape(-1, 2).astype(float)
    return have[f]
def band(x, low=None, high=None):
    if high: x = sosfiltfilt(butter(2, high, 'low', fs=R, output='sos'), x, axis=0)
    if low: x = sosfiltfilt(butter(2, low, 'high', fs=R, output='sos'), x, axis=0)
    return x
def lay(f, t, db, start=0.0, dur=None, rate=1.0, fin=0.005, fout=0.05, pan=0.0, low=None, high=None, room=0.0, back=False, to=None):
    """`rate` below 1 slows a sound and lowers it with it. `room` sends it to the shared space. `db` is its peak-free level, `pan` -1 left to 1 right."""
    x = load(f)[int(start * R):None if dur is None else int((start + dur * rate) * R)]
    if back: x = x[::-1]
    if rate != 1.0: p = np.arange(0, len(x) - 1, rate); i = p.astype(int); g = (p - i)[:, None]; x = x[i] * (1 - g) + x[i + 1] * g
    x = band(x, low, high) if (low or high) else x.copy(); n = len(x); a, b = min(n, int(fin * R)), min(n, int(fout * R))
    if a: x[:a] *= np.sin(np.linspace(0, np.pi / 2, a))[:, None] ** 2
    if b: x[n - b:] *= np.cos(np.linspace(0, np.pi / 2, b))[:, None] ** 2
    x *= 10 ** (db / 20); x[:, 0] *= np.cos((pan + 1) * np.pi / 4) * 1.414; x[:, 1] *= np.sin((pan + 1) * np.pi / 4) * 1.414
    s = int(round(t * R)); k = max(0, -s); s += k; x = x[k:k + max(0, N - s)]; dest = effects if to is None else to; dest[s:s + len(x)] += x * (1 - 0.4 * room); wet[s:s + len(x)] += x * room
def dice(i, k=0): v = np.sin(i * 127.1 + k * 311.7 + 74.7) * 43758.5453; return v - np.floor(v)

# ---- music: Brahms. The Third's slow tune at the bench and at home; between them one long climb, the opening of the First over its drum, into its Allegro
BEAT = 0.727; up = when('storm', 0.17); touch = when('smash', 3.76); last = when('title', 1.5); wall = when('city', 2.85); found = when('city', 11.62); splash = when('bench', 8.146)
lay('b3-3.flac', when('bench', 0.5), 10, 0.1, splash - when('bench', 0.5) + 0.15, fin=0.4, fout=0.5, to=music)
lay('b3-3.flac', splash - 0.3, 10, 0.1 + splash - 0.3 - when('bench', 0.5), up - splash + 0.2, fin=0.6, fout=0.5, high=520, to=music)  # the same, heard from under the water
beats = round((touch - up) / BEAT); lay('b1-1.flac', touch - beats * BEAT, 2, 0.27, beats * BEAT + 0.03, fin=0.004, fout=0.03, to=music)
quiet = when('home', 0.4); lay('b1-1.flac', touch - 0.05, 2.5, 172.40, quiet - touch + 1.2, fin=0.004, fout=3.4, to=music)
lead = last - quiet; lay('b3-3.flac', quiet, 11, 366.45 - lead, lead + 3.6, fin=2.2, fout=0.8, to=music)

# ---- the bench: something heavy goes over, everything loose begins to talk, the marble is off
q = when('bench', 0.0); lay('deep.wav', q, 3, 30, 7.4, rate=0.6, fin=1.6, fout=2.4, high=170); lay('Explosions-LS100152.wav', q + 0.5, -15, 0.58, 5.2, rate=0.4, fin=1.4, fout=2.2, high=140)
def shake(t): g = lambda a, b: (lambda x: x * x * (3 - 2 * x))(min(1, max(0, (t - a) / (b - a)))); return g(0.7, 1.7) * (1 - 0.72 * g(2.5, 4.2))
TOOLS = (('impactMetal_light_00%d.ogg', -19, 1.0, -0.5), ('impactTin_medium_00%d.ogg', -25, 1.2, 0.5), ('impactWood_light_00%d.ogg', -18, 0.9, -0.1), ('impactGlass_light_00%d.ogg', -29, 0.8, 0.35), ('impactPlate_light_00%d.ogg', -27, 1.1, -0.75)); t = 0.7; i = 0
while t < 6.6:
    k = shake(t); f, g, r, pan = TOOLS[int(5 * dice(i, 71))]; lay(f % (i % 5), q + t, g + 20 * np.log10(max(0.02, k)) - 5 * dice(i, 72), rate=r * (0.92 + 0.16 * dice(i, 73)), fin=0.002, fout=0.06, pan=pan, room=0.15); t += (0.055 + 0.07 * dice(i, 74)) / max(0.35, k); i += 1
lay('roll2.wav', when('bench', 2.4), -10, 0.1, 4.45, fin=1.2, fout=0.08, room=0.12); lay('rollby.wav', when('bench', 3.0), -13, 0.32, 3.9, rate=0.92, fin=1.6, fout=0.05, low=90, room=0.12, pan=0.1); lay('impactGlass_light_001.ogg', when('bench', 6.9), -21, rate=0.8, room=0.2)
lay('atlantic.wav', when('bench', 6.9), -8, 30, 1.35, rate=0.5, fin=0.8, fout=0.05, low=180, high=1500)
# ---- the glass, slower than life: everything deep and long, and on into the sea
c = splash; lay('dive.wav', c, -3, 0.17, 4.6, rate=0.30, fin=0.03, fout=2.4, high=1500, room=0.25); lay('grape.wav', c, 6, 1.36, 2.6, rate=0.16, fin=0.02, fout=1.2, high=2600, room=0.3)
for i in range(12): lay('drops.wav', c + 0.7 + 2.2 * dice(i, 1) ** 0.8, -9 - 9 * dice(i, 2), (0.50, 2.02, 3.32, 5.66, 8.22, 8.98)[i % 6], 0.32, rate=0.42 + 0.35 * dice(i, 3), fin=0.002, fout=0.2, pan=1.4 * dice(i, 4) - 0.7, room=0.5)
u = when('under', 0.0); lay('under.wav', c + 0.6, -14, 5, up - c - 0.6, fin=2.0, fout=0.05, high=700); lay('whale.wav', u + 0.5, -21, 14, 4.6, rate=0.8, fin=1.2, fout=0.6, high=1400, room=0.2); lay('deep.wav', u + 1.2, 5, 60, 3.4, rate=0.45, fin=1.3, fout=1.3, high=150)
lay('wavesplash.wav', up - 2.0, -9, 2.9, 2.0, rate=0.7, back=True, fin=1.5, fout=0.03, high=2200); lay('blast1.wav', up - 2.0, -6, 0, 2.0, rate=0.6, back=True, fin=1.4, fout=0.02, high=160)
# ---- out of the sea, and through the air to the town: all the air is back
s = when('storm', 0.0); air = wall - s; lay('atlantic.wav', s, -3, 17.0, air, fin=0.05, fout=0.05, low=60); lay('bigwaves.wav', s, -5, 40, LONG['storm'] + 1.5, fin=0.05, fout=1.5)
lay('bigsplash.wav', up - 0.04, 0, 0.0, 1.75 / 0.62, rate=0.62, fin=0.002, fout=0.6, room=0.15); lay('wavesplash.wav', up, -3, 2.95, 4.6, rate=0.85, fin=0.01, fout=1.2, pan=-0.2, room=0.1); lay('Explosion-LS100155.wav', up - 0.02, -9, 0.6, 1.4, rate=0.6, fin=0.002, fout=0.6, high=260)
f = when('city', 0.3); lay('atlantic.wav', f - 1.0, 3, 70, wall - f + 0.95, rate=1.5, fin=1.9, fout=0.05, low=350, high=5200); lay('Explosions-LS100150.wav', f + 0.75, -13, 0.33, 2.0, rate=0.7, fin=0.002, fout=0.4, high=900, pan=0.4, room=0.4); lay('blast1.wav', wall - 1.3, -5, 0, 1.3, rate=0.7, back=True, fin=0.9, fout=0.01, high=260)
# ---- the wall, slower than life, then back to its speed
b = wall; lay('Explosion-LS100155.wav', b - 0.01, -2, 0.58, 1.9, rate=0.5, fin=0.002, fout=0.9, high=1800, room=0.2); lay('blast1.wav', b, 0, 0, 5, rate=0.75, fin=0.002, fout=2.5, high=700, room=0.15); lay('bricks.wav', b + 0.05, 2, BR := 17.0, 4.0, rate=0.7, fin=0.01, fout=1.2, room=0.15)
for i in range(30): lay('impactMining_00%d.ogg' % (i % 5), b + 0.02 + 3.0 * dice(i, 11) ** 1.4, -8 - 12 * dice(i, 12), rate=0.42 + 0.45 * dice(i, 13), fin=0.001, fout=0.08, pan=1.7 * dice(i, 14) - 0.85, room=0.25)
# ---- the street: they run, it rolls between them
w = when('city', 5.0); long = found - w; lay('night.wav', w - 1.5, 9, 60, long + 4, fin=1.5, fout=1.2); lay('rollby.wav', w, -4, 0.4, 5.4, rate=0.75, fin=0.6, fout=0.3, high=1200, room=0.15); lay('roll2.wav', w, -10, 0.0, long, rate=0.62, fin=0.8, fout=0.25, high=2600, room=0.2)
for i in range(64): lay('footstep_concrete_00%d.ogg' % (i % 5), w + 0.1 + (long + 0.6) * (i + dice(i, 41)) / 64, -13 - 9 * dice(i, 42), rate=1.0 + 0.25 * dice(i, 43), pan=1.8 * dice(i, 44) - 0.9, room=0.25)
k = when('city', 5.42)
for t, far, side in ((0.5, 116, 0.3), (1.9, 30, -0.45), (3.3, 72, -0.4), (4.5, 40, 0.5), (5.3, 84, -0.1)):
    near = far < 35; g = -20 * np.log10(far / 34) * 0.75; src, st = (('Explosion-LS100155.wav', 0.6), ('Explosions-LS100150.wav', 0.33), ('Explosions-LS100152.wav', 0.58))[int(far) % 3]; lay('Explosion-LS100155.wav' if near else src, k + t + 0.03, (0 if near else -4) + g, 0.6 if near else st, 1.0 if near else 0.95, rate=0.8 if near else 0.7, fin=0.001, fout=0.5, pan=side, high=None if near else 1600, room=0.3)
    if near: lay('blast1.wav', k + t, 2, 0, 4.6, fin=0.001, fout=2.0, room=0.1, pan=side * 0.5); lay('bricks.wav', k + t + 0.25, 2, BR + 86.2, 4.4, fin=0.1, fout=1.2, pan=side * 0.6); [lay('impactGlass_heavy_00%d.ogg' % (i % 5), k + t + 0.06 + 1.1 * dice(i, 31) ** 2, -9 - 9 * dice(i, 32), rate=0.8 + 0.5 * dice(i, 33), pan=2 * dice(i, 34) - 1, room=0.3) for i in range(16)]
# ---- the beam: it strikes, the glass rings, and up it goes
lay('Explosion-LS100155.wav', found, -2, 0.6, 1.3, rate=0.7, fin=0.001, fout=0.6, high=2400, room=0.3); lay('blast1.wav', found, -1, 0, 4, rate=0.6, fin=0.002, fout=2.0, high=300); a = when('ascend', FIRST['ascend']); out = START['smash'] + 0.6
for i in range(5): lay('impactBell_heavy_00%d.ogg' % i, found + 0.02 + 0.09 * i, -20, rate=0.30 + 0.05 * i, fin=0.01, fout=1.2, room=0.8, pan=0.5 * (-1) ** i)
lay('atlantic.wav', found + 0.5, 3, 40, out - found - 0.5, rate=0.8, fin=1.8, fout=1.8, low=250, high=2600); lay('deep.wav', found + 0.3, 2, 20, out - found, rate=0.55, fin=1.2, fout=1.5, high=230)
# ---- space: no air, so no sound but what comes through the glass
lay('deep.wav', out - 0.8, -4, 60, touch - out + 0.8, rate=0.5, fin=0.8, fout=0.01, high=200); lay('Explosion-LS100155.wav', touch, -2, 0.6, 4.0, rate=0.22, fin=0.004, fout=2.0, high=130); lay('blast1.wav', touch, 0, 0, 9, rate=0.35, fin=0.01, fout=4, high=95)
for i in range(26): lay(('impactMetal_heavy_00%d.ogg' if i % 3 else 'impactPlate_heavy_00%d.ogg') % (i % 5), touch + 0.4 + 7.0 * dice(i, 51), -13 - 8 * dice(i, 52), rate=0.13 + 0.16 * dice(i, 53), fin=0.01, fout=0.4, high=300, pan=1.4 * dice(i, 54) - 0.7, room=0.7)
# ---- home: the last of the rattle dies away; the morning; a hand
h = when('home', 0.0); lay('night.wav', h + 0.6, 2, 120, LONG['home'] - 0.6, fin=1.5, fout=0.6, high=900); lay('deep.wav', h + 0.3, -3, 30, 2.8, rate=0.6, fin=0.5, fout=2.0, high=170); t = 0.5; i = 200
while t < 2.6: k = max(0.03, 0.42 * (1 - (t - 0.5) / 2.1) ** 1.5); f, g, r, pan = TOOLS[int(5 * dice(i, 71))]; lay(f % (i % 5), h + t, g + 20 * np.log10(k), rate=r, fin=0.002, fout=0.06, pan=pan, room=0.15); t += (0.05 + 0.07 * dice(i, 74)) / max(0.3, k * 1.6); i += 1
lay('roll1.wav', when('home', 4.75), -4, 1.13, 0.24, fin=0.004, fout=0.08, room=0.15); lay('impactGlass_light_003.ogg', when('home', 4.72), -26, rate=0.9, room=0.15)
# ---- the name: it lands, and hops three times
for t, g in ((1.5, -8), (1.734, -15), (1.833, -21), (1.874, -27)): lay('impactGlass_light_000.ogg', when('title', t), g, rate=0.92, room=0.35); lay('impactMetal_light_001.ogg', when('title', t), g - 5, rate=1.25, room=0.35)

# ---- one space for all, then the balance: the music gives way a little when something large happens
rng = np.random.default_rng(3); L = int(2.4 * R); tail = band(rng.standard_normal((L, 2)), 160, 5200) * np.exp(-np.arange(L) / R * 2.9)[:, None]; tail[:int(0.012 * R)] = 0; tail /= np.sqrt((tail ** 2).sum(0)); space = np.stack([fftconvolve(wet[:, j], tail[:, j])[:N] for j in (0, 1)], 1) * 0.5
fx = effects + space; W = int(0.03 * R); loud = np.sqrt(np.convolve((fx ** 2).mean(1), np.ones(W) / W, 'same')); duck = 1 / (1 + 1.1 * np.clip(loud - 0.10, 0, 0.6)); duck = np.convolve(duck, np.ones(int(0.12 * R)) / int(0.12 * R), 'same')[:, None]
mix = music * duck + fx * 0.8; mix = mix[:int(TOTAL * R)]; e = int(0.6 * R); mix[-e:] *= np.linspace(1, 0, e)[:, None]
pre = OUT.replace('.wav', '.pre.wav'); subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-f', 'f32le', '-ar', str(R), '-ac', '2', '-i', '-', '-c:a', 'pcm_f32le', pre], input=mix.astype(np.float32).tobytes(), check=True)
said = subprocess.run(['ffmpeg', '-nostdin', '-i', pre, '-af', 'ebur128=peak=true', '-f', 'null', '-'], capture_output=True, text=True).stderr; I = float(said.split('Integrated loudness:')[1].split('I:')[1].split('LUFS')[0]); gain = -16 - I
subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-i', pre, '-af', f'volume={gain}dB,alimiter=limit=0.86:attack=3:release=120:level=false', '-c:a', 'pcm_s24le', '-ar', str(R), OUT], check=True)
db = lambda x: int(20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-6)); names = list(START)
for n in names: a, z = int(START[n] * R), int((START[n] + LONG[n]) * R); print('%-7s %6.2f  music %s  effects %s' % (n, START[n], ' '.join(str(db((music * duck)[i:i + R])) for i in range(a, min(z, N), R)), ' '.join(str(db(fx[i:i + R] * 0.8)) for i in range(a, min(z, N), R))))
print(json.dumps({'seconds': round(TOTAL, 2), 'was': I, 'starts': {k: round(v, 2) for k, v in START.items()}, 'up': round(up, 2), 'wall': round(wall, 2), 'found': round(found, 2), 'touch': round(touch, 2), 'last': round(last, 2)}))
