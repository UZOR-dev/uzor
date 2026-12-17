"""Inspect a Studio stereo master and optional dry parts, without playing or changing them."""
import argparse
import csv
from fractions import Fraction
import json
from pathlib import Path
import struct
import numpy as np

RATE = 48000
STEMS = ("drums", "bass", "chords", "lead", "fx")
EDGES = (0, 20, 250, 4000, 8000, 20000, 24000)
BANDS = ("sub20", "bass", "mid", "presence", "air", "over20k")
N, HOP = 2048, 240  # spectral difference, five milliseconds per hop
RAMP = 384  # eight milliseconds on each side of an onset


def read_wave(path, dry):
    """Walk RIFF chunks. Return a read-only interleaved stereo array."""
    with path.open("rb") as f:
        riff, size, wave = struct.unpack("<4sI4s", f.read(12))
        end = size + 8
        if riff != b"RIFF" or wave != b"WAVE" or end > path.stat().st_size:
            raise ValueError(f"{path}: invalid or truncated RIFF/WAVE")
        fmt = data = None
        while f.tell() < end:
            key, n = struct.unpack("<4sI", f.read(8))
            stop = f.tell() + n
            if stop > end:
                raise ValueError(f"{path}: partial WAV chunk")
            if key == b"fmt ":
                if fmt is not None:
                    raise ValueError(f"{path}: multiple format chunks")
                fmt = f.read(min(n, 40))
            elif key == b"data":
                if data:
                    raise ValueError(f"{path}: multiple data chunks")
                data = f.tell(), n
            f.seek(stop + (n & 1))
    if not fmt or not data:
        raise ValueError(f"{path}: missing format or audio")
    tag, channels, rate, byte_rate, stride, bits = struct.unpack_from("<HHIIHH", fmt)
    if tag == 65534:
        ext, valid, mask, tag = struct.unpack_from("<HHIH", fmt, 16)
        if ext < 22 or valid not in (0, bits) or mask not in (0, 3) or fmt[26:] != bytes.fromhex("000000001000800000aa00389b71"):
            raise ValueError(f"{path}: unsupported extensible WAV layout")
    expected = (3, 32, 8) if dry else (1, 16, 4)
    if (tag, bits, stride) != expected or channels != 2 or rate != RATE or byte_rate != RATE * stride:
        raise ValueError(f"{path}: expected stereo 48 kHz {'float32' if dry else 'PCM16'}")
    offset, n = data
    if not n or n % stride:
        raise ValueError(f"{path}: empty or incomplete stereo samples")
    return np.memmap(path, dtype="<f4" if dry else "<i2", mode="r", offset=offset, shape=(n // stride, 2))


def samples(x):
    y = x.astype(np.float64, subok=False)
    if x.dtype.kind == "i":
        y /= 32768
    elif not np.isfinite(y).all():
        raise ValueError("nonfinite float sample")
    return y


def db(power):
    return round(float(10 * np.log10(power)), 4) if power > 0 else None


def band_energy(x):
    """Split stereo energy using a sine window with squared overlap-add unity."""
    n = 4096
    half = n // 2
    padded = np.pad(x, ((half, n - 1), (0, 0)))
    windows = np.lib.stride_tricks.sliding_window_view(padded, n, axis=0)[::half]
    spectra = np.fft.rfft(windows * np.sin(np.pi * (np.arange(n) + .5) / n))
    power = (np.abs(spectra) ** 2).sum(axis=(0, 1)) / n
    power[1:-1] *= 2
    return np.add.reduceat(power, np.searchsorted(np.fft.rfftfreq(n, 1 / RATE), EDGES[:-1]))


def readings(x):
    return np.r_[len(x), np.sum(x * x, axis=0), np.dot(x[:, 0], x[:, 1]), band_energy(x)]


def levels(total, peaks):
    count, l, r, cross, *bands = total
    power = (l + r) / (count * 2)
    peak = float(max(peaks))
    return dict(rms_dbfs=db(power), peak_dbfs=db(peak * peak),
                crest_db=db(peak * peak / power) if power else None,
                lr_rms_dbfs=[db(l / count), db(r / count)],
                lr_sample_peak_fs=list(map(float, peaks)),
                lr_corr=round(float(cross / np.sqrt(l * r)), 6) if l * r else None,
                side_fraction=round(float(.5 - cross / (l + r)), 6) if power else None,
                bands_dbfs={name: db(v / (2 * count)) for name, v in zip(BANDS, bands)})


def flux(y):
    """Positive spectral difference. Left and right energies are summed, never downmixed."""
    win = np.hanning(N)
    weight = np.full(N // 2 + 1, 1. / (N * (win @ win)))
    weight[[0, -1]] *= .5
    prev = np.zeros_like(weight)
    values = []
    for pos in range(0, len(y), 128 * HOP):
        start = pos - N // 2
        stop = min(pos + 128 * HOP, len(y)) + N // 2 - 1
        raw = samples(y[max(0, start):stop])
        raw = np.pad(raw, ((max(0, -start), max(0, stop - len(y))), (0, 0)))
        frames = np.lib.stride_tricks.sliding_window_view(raw, N, axis=0)[::HOP]
        magnitudes = np.sqrt((np.abs(np.fft.rfft(frames * win)) ** 2).sum(axis=1) * weight)
        delta = np.diff(magnitudes, axis=0, prepend=prev[None])
        values.extend(np.linalg.norm(np.maximum(delta, 0), axis=1))
        prev = magnitudes[-1]
    return np.asarray(values)


def refine(y, center):
    """Find the sharpest rise using adjacent eight-ms windows, emphasizing edges."""
    first = max(0, center - N // 2)
    last = min(len(y), center + N // 2)
    a, b = first - RAMP - 1, last + RAMP - 1
    x = np.pad(samples(y[max(0, a):b]), ((max(0, -a), max(0, b - len(y))), (0, 0)))
    edges = (np.diff(x, axis=0) ** 2).mean(axis=1)
    power = edges + (x[1:] ** 2).mean(axis=1) / 16
    integ = np.r_[0., power.cumsum()]
    jumps = integ[2 * RAMP:] - 2 * integ[RAMP:-RAMP] + integ[:-2 * RAMP]
    j = len(jumps) - 1 - int(np.argmax(jumps[::-1]))
    # Refine short clicks against sustained material. Ignore edges generated
    # by zero-padding at EOF, where even a constant tone has positive flux.
    region = edges[RAMP:RAMP + len(jumps)]
    top = int(np.argmax(region))
    threshold = 4 * np.quantile(region, .99)
    if region[top] > threshold:
        if top and region[top - 1] > threshold:
            top -= 1
        if jumps[top] > 0:
            return first + top, jumps[top]
    if last == len(y) and first > 0 and jumps[j] < .6 * (integ[j + 2 * RAMP] - integ[j + RAMP]):
        return first + j, 0
    return first + j, jumps[j]


def attacks(y, step, fps):
    f = flux(y)
    local = np.lib.stride_tricks.sliding_window_view(np.pad(f, 20), 41)
    med = np.median(local, axis=1)
    mad = np.median(np.abs(local - med[:, None]), axis=1)
    picked = (f >= local[:, 17:24].max(axis=1)) & (f > np.maximum(.0001, med + 5 * mad))
    candidates = []
    for i, rise in sorted(refine(y, int(t) * HOP) for t in np.flatnonzero(picked)):
        if rise <= 0:
            continue
        if candidates and i - candidates[-1][0] < RATE * .03:
            if rise <= candidates[-1][1]:
                continue
            candidates.pop()
        candidates.append((i, rise))
    out = []
    for i, _ in candidates:
        tick = round(i / step)
        target = round(tick * step)
        delay = i - target
        x = samples(y[i:i + RATE // 50])
        hit = dict(sample=i, seconds=round(i / RATE, 6), grid_bar=1 + tick // 16, step=1 + tick % 16,
                   grid_sample=target, offset_samples=delay, offset_ms=round(1000 * delay / RATE, 4),
                   rms_20ms_dbfs=db(np.mean(x ** 2)), peak_20ms_dbfs=db(np.max(x ** 2)))
        if fps:
            hit["frame"] = int(i * fps // RATE)
        out.append(hit)
    return out

def timing(events):
    offsets = [e["offset_ms"] for e in events]
    return dict(attack_count=len(events), median_offset_ms=round(float(np.median(offsets)), 4) if offsets else None,
                median_abs_offset_ms=round(float(np.median(np.abs(offsets))), 4) if offsets else None)


def inspect(path, dry, step, fps, required=None):
    y = read_wave(path, dry)
    if dry and required is not None and len(y) > required:
        # A partial last bar of Studio source may have silent padding.
        score = path.with_name("score.json")
        if (score.is_file() and json.loads(score.read_bytes()).get("durationSamples") == required
                and not np.any(y[required:])):
            y = y[:required]
    if required is not None and len(y) != required:
        raise ValueError(f"{path}: {len(y)} samples per channel, master has {required}")
    hits = attacks(y, step, fps)
    rows = []
    first = j = 0
    peak = np.zeros(2)
    positions = np.zeros(2, dtype=int)
    total = np.zeros(4 + len(BANDS))
    while first < len(y):
        bar = len(rows) + 1
        end = min(len(y), round(bar * 16 * step))
        x = samples(y[first:end])
        energy = readings(x)
        p = np.argmax(np.abs(x), axis=0)
        tops = np.abs(x[p, [0, 1]])
        positions[tops > peak] = p[tops > peak] + first
        total += energy
        peak = np.maximum(peak, tops)
        k = j
        while j < len(hits) and hits[j]["sample"] < end:
            j += 1
        here = hits[k:j]
        # Rank the measured interval after each onset, independently for each stream.
        strong = sorted(here, key=lambda e: e["rms_20ms_dbfs"] if e["rms_20ms_dbfs"] is not None else -np.inf,
                        reverse=True)[:4]
        rows.append(dict(bar=bar, start_sample=first, end_sample=end, start_s=round(first / RATE, 6),
                         **levels(energy, tops), **timing(here), lr_peak_sample=[int(first + pos) if v else None for pos, v in zip(p, tops)],
                         accents=[dict(sample=e["sample"], grid_bar=e["grid_bar"], step=e["step"],
                                       offset_ms=e["offset_ms"]) for e in strong]))
        first = end
    return dict(file=path.name, encoding="float32" if dry else "pcm16", samples_per_channel=len(y),
                summary=dict(**levels(total, peak), **timing(hits), lr_peak_sample=[int(pos) if v else None for pos, v in zip(positions, peak)]),
                bars=rows, attacks=hits)


def analyze(mix, bpm, stems=None, fps=None):
    bpm = Fraction(str(bpm))
    fps = Fraction(str(fps)) if fps is not None else None
    if not 0 < bpm <= RATE * 15 or (fps is not None and fps <= 0):
        raise ValueError("use positive rates and at least one sample per sixteenth")
    step = Fraction(RATE * 15) / bpm
    tracks = {"master": inspect(mix, False, step, fps)}
    n = tracks["master"]["samples_per_channel"]
    if stems:
        for name in STEMS:
            tracks[name] = inspect(stems / (name + ".wav"), True, step, fps, n)
    return dict(schema="studio.listen.1",
                clock=dict(rate_hz=RATE, samples_per_channel=n, seconds=round(n / RATE, 6),
                           bpm=float(bpm), bpm_ratio=str(bpm), meter="4/4", sixteenth_samples=str(step),
                           fps=str(fps) if fps else None, origin_sample=0),
                method=dict(positions="Zero-based samples per channel and frames. One-based bars and steps. Ends exclusive.",
                            offsets="Measured candidate minus nearest sixteenth, positive means late.",
                            detector="Positive spectral difference, 2048-point Hann / 240 hop, local median + 5 MAD, 8 ms rise refinement, 30 ms separation.",
                            accents="Strongest four candidates per actual bar by stereo RMS in the next 20 ms, truncated at file end.",
                            level="Stereo RMS relative to sample amplitude 1.0. Peaks are sample peaks. Null indicates undefined or -infinity.",
                            stereo="L,R order. Normalized channel dot product. Side fraction = energy(L-R)/(energy(L-R)+energy(L+R)).",
                            bands_hz={k: list(a) for k, a in zip(BANDS, zip(EDGES, EDGES[1:]))},
                            spectrum="4096 samples, sine window, 50% overlap. Upper limits exclusive except Nyquist."),
                tracks=tracks)


def write_report(result, directory):
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "report.json").write_text(json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    fields = ("bar", "start_s", "rms_dbfs", "peak_dbfs", "crest_db", "side_fraction", "lr_corr",
              "attack_count", "median_offset_ms", "median_abs_offset_ms")
    with (directory / "bars.tsv").open("w", newline="", encoding="utf-8") as file:
        table = csv.writer(file, delimiter="\t", lineterminator="\n")
        table.writerow(["track", *fields, *(k + "_dbfs" for k in BANDS), "accent_grid_bar.step@offset_ms"])
        print("Master      RMS    peak   crest    bass     mid     air   side%    hits    accents (bar.step@ms)")
        for name, stream in result["tracks"].items():
            for row in stream["bars"]:
                accents = " ".join(f"{e['grid_bar']}.{e['step']:02}@{e['offset_ms']:+.1f}" for e in row["accents"])
                band = row["bands_dbfs"]
                table.writerow([name, *(row[f] for f in fields), *band.values(), accents])
                if name == "master":
                    cols = [row[f] for f in fields[2:5]] + [band[f] for f in ("bass", "mid", "air")]
                    side = row["side_fraction"]
                    cols.append(None if side is None else 100 * side)
                    nums = "".join(f"{v:8.1f}" if v is not None else "       -" for v in cols)
                    print(f"{row['bar']:5}{nums}{row['attack_count']:8}    {accents}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mix", type=Path, help="stereo PCM16 master WAV, 48 kHz")
    parser.add_argument("--bpm", required=True, help="explicit tempo (4/4, first downbeat at sample 0)")
    parser.add_argument("--stems", type=Path, help="optional directory of five stereo float32 dry WAVs")
    parser.add_argument("--fps", help="optional constant picture rate such as 30 or 30000/1001")
    parser.add_argument("--out", type=Path, required=True, help="directory for report.json and bars.tsv")
    args = parser.parse_args()
    try:
        write_report(analyze(args.mix, args.bpm, args.stems, args.fps), args.out)
    except (ValueError, OSError, struct.error, ZeroDivisionError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
