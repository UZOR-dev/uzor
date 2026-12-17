"""Original percussion and bell sounds for the portable Studio sampler.

This is an offline source generator. The player decodes the resulting WAVs
in Rust. Each note gets its own random stream and a short release.
"""
import io
from math import exp, sin, tanh, tau
from random import Random
import wave


def pulse(t, base, glide, drop, decay):
    return sin(tau * (base * t + glide * (1 - exp(-t * drop)))) * exp(-decay * t)


def metallic(t, base, layers, rate):
    return sum(sin(tau * t * base * f) * exp(-(rate + d) * t) * a for f, d, a in layers)


def burst(t, at, decay):
    return exp(-(t - at) * decay) if t >= at else 0


# Length, sample rate, channel count, bytes per sample and target peak.
VOICES = {
    "cobalt": (.38, 44100, 1, 3, .68),
    "snap": (.21, 48000, 2, 2, .51),
    "tinsel": (.12, 96000, 1, 3, .17),
    "pearl": (.60, 48000, 2, 2, .20),
    "knock": (.16, 48000, 1, 2, .62),
    "steam": (.28, 44100, 2, 2, .35),
    "dust": (.085, 48000, 1, 2, .16),
    "reed": (.45, 44100, 2, 3, .23),
}


def tone(name, t, phase, raw, hp, lp):
    if name == "cobalt":
        return tanh(1.54 * pulse(t, 49, 1.94, 58, 14) + .43 * raw * exp(-250 * t))
    if name == "snap":
        return (raw * sum(burst(t, w, 120) for w in [0, .013, .024])
                + lp * 1.3 * burst(t, .033, 32) + .28 * pulse(t, 190, 1, 30, 30))
    if name == "tinsel":
        layers = [(1, 0, 1), (1.6, 4, .9), (2.4, 8, .6)]
        return (.72 * hp + .16 * metallic(t, 4220, layers, 8)) * exp(-55 * t)
    if name == "pearl":
        layers = [(1, 0, 1), (2.008, 4, .29), (2.952, 3, .19), (4.1, 18, .27), (7.7, 25, .07)]
        return metallic(phase, 659.255, layers, 9)
    if name == "knock":
        return pulse(t, 136, 1.4, 54, 30) + .24 * pulse(t, 320, .31, 64, 25) + .35 * hp * exp(-240 * t)
    if name == "steam":
        return .62 * pulse(phase, 238, .64, 60, 26) + hp * .38 * exp(-29 * t) + raw * .53 * exp(-22 * t)
    if name == "dust":
        return (raw - lp) * (.61 + .28 * sin(tau * 426 * t)) * exp(-80 * t)
    if name == "reed":
        carrier = sin(tau * 329.628 * phase + 2.42 * exp(-11 * t) * sin(tau * 990.31 * phase))
        return (carrier + .37 * sin(tau * 659.26 * t)) * exp(-10 * t)
    raise ValueError(name)


def render(name):
    length, rate, channels, width, level = VOICES[name]
    rng = Random(705 + 14 * list(VOICES).index(name))
    out = []
    prev = [0, 0]
    lp = [0, 0]
    for i in range(round(rate * length)):
        shared = rng.uniform(-1, 1)
        t = i / rate
        for c in range(channels):
            raw = .7 * shared + .3 * rng.uniform(-1, 1)
            hp = raw - prev[c]
            prev[c] = raw
            lp[c] += .48 * (raw - lp[c])
            a = tone(name, t, t * (1 + .002 * c), raw, hp, lp[c])
            out.append(a * min(1, t / .00031) * min(1, (length - t) / .018))
    peak = max(abs(a) for a in out)
    full_scale = (1 << (8 * width - 1)) - 1
    data = b"".join(round(a / peak * level * full_scale).to_bytes(width, "little", signed=True) for a in out)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setparams((channels, width, rate, 0, "NONE", "not compressed"))
        w.writeframes(data)
    return buf.getvalue()
