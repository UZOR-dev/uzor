"""Decoded programme audio and optional offline ASR. No instrument model."""
from pathlib import Path
import json
import struct
import wave

RATE = 48000


def recognize(segment, model, language, query):
    import numpy as np
    import vosk
    if not model.is_dir():
        raise ValueError("Provide a local Vosk model directory")
    first, pcm = segment
    # Anti-alias before reducing a stereo 48 kHz review to mono 16 kHz.
    mono = pcm.mean(axis=1)
    filt = np.sinc(np.arange(-24, 25)*.299)*np.hamming(49)
    data = np.convolve(mono, filt/filt.sum(), "full")[24:24+len(mono):3]
    samples = np.rint(data).clip(-32768,32767).astype("<i2").tobytes()
    vosk.SetLogLevel(-1)
    try:
        reader = vosk.KaldiRecognizer(vosk.Model(str(model)), 16000)
        reader.SetWords(True)
        words = []
        for i in range(0, len(samples), 8000):
            if reader.AcceptWaveform(samples[i:i+8000]):
                words.extend(json.loads(reader.Result()).get("result", []))
        words.extend(json.loads(reader.FinalResult()).get("result", []))
    except Exception:
        raise ValueError("Offline speech recognition failed") from None
    cues, group = [], []
    for i, word in enumerate(words):
        a,b = (first+max(0,min(len(pcm),round(word[t]*RATE))) for t in ("start","end"))
        group.append(dict(text=word["word"], start_s=a/RATE, end_s=b/RATE,
                          source_samples=[a,b], confidence=word.get("conf")))
        if (len(group)>=10 or i+1==len(words) or words[i+1]["start"]-word["end"]>.36):
            line = " ".join(w["text"] for w in group)
            cues.append(dict(start_s=group[0]["start_s"], end_s=group[-1]["end_s"], text=line,
                             words=group, match=bool(query and query.casefold() in line.casefold())))
            group=[]
    return dict(status="available" if cues else "no_words", language=language, origin="machine",
                engine="vosk", model=model.name, timing="estimated words", cues=cues,
                coverage=[[c["start_s"], c["end_s"]] for c in cues])


def transcript(out, text):
    import html
    def stamp(t):
        ms=round(1000*t)
        h,ms=divmod(ms,3600000)
        m,ms=divmod(ms,60000)
        return f"{h:02}:{m:02}:{ms//1000:02}.{ms%1000:03}"
    (out/"transcript.json").write_text(json.dumps(text,ensure_ascii=False,indent=2),encoding="utf-8")
    lines=["WEBVTT",""]
    for row in text["cues"]:
        lines += [stamp(max(0,row["start_s"]))+" --> "+stamp(row["end_s"]),html.escape(row["text"]),""]
    (out/"transcript.vtt").write_text("\n".join(lines)+"\n",encoding="utf-8")


def prepare(root, pcm, has_audio):
    import numpy as np
    project=root/"Project"
    project.mkdir()
    if has_audio:
        with wave.open(str(root/"mix.wav"),"wb") as w:
            w.setparams((2,2,RATE,0,"NONE","NONE"))
            w.writeframes(pcm.tobytes())
    # Bars allocate storage in the existing editor. The actual length is
    # expressed in samples. No tempo, pitch, beat or stem is inferred.
    bars=(len(pcm)+95999)//96000
    size=bars*96000*8
    with (project/"source.wav").open("xb") as file:
        file.write(struct.pack("<4sI8sIHHIIHH4sI",b"RIFF",size+36,b"WAVEfmt ",16,3,2,
                               RATE,RATE*8,8,32,b"data",size))
        file.write((pcm.astype("<f4")/32768.).tobytes())
        file.write(bytes(size-len(pcm)*8))
    return dict(version=1, fps=30, bpm=120, bars=bars, durationSamples=len(pcm), master="linear",
                performance={},desk=dict(channel=4), review=dict(mode="speech"))
