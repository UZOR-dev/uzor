"""Decoded programme audio and optional offline ASR. No instrument model."""
from pathlib import Path
import json
import struct
import wave

RATE = 48000


def recognize(segment, model, language, query):
    import numpy as np
    if not model.is_dir():
        raise ValueError("Provide a local Vosk or CTranslate2 Whisper model directory")
    first, pcm = segment
    # Anti-alias before reducing a stereo 48 kHz review to mono 16 kHz.
    mono = pcm.mean(axis=1)
    filt = np.sinc(np.arange(-24, 25)*.299)*np.hamming(49)
    data = np.convolve(mono, filt/filt.sum(), "full")[24:24+len(mono):3]
    samples = np.rint(data).clip(-32768,32767).astype("<i2").tobytes()
    if (model/"model.bin").is_file():
        from faster_whisper import WhisperModel
        try:
            reader = WhisperModel(str(model), device="cpu", compute_type="int8",
                                  cpu_threads=3, local_files_only=True)
            if not np.any(data):
                return group_words([],first,len(pcm),model,language,query,"faster-whisper")
            # Disable sampling retries. The same ambiguous loop must not
            # produce different quotes on successive inspection runs.
            parts,info = reader.transcribe(data.astype(np.float32)/32768., temperature=0.0,
                language=None if language=="und" else language.split("-")[0], beam_size=4,
                condition_on_previous_text=False,word_timestamps=True)
            words = [dict(start=w.start,end=w.end,word=w.word.strip(),conf=w.probability)
                     for line in parts if line.no_speech_prob<.65 and line.avg_logprob>-1.2
                     for w in line.words or [] if w.end>w.start and w.word.strip()]
            # The first word can span the initial quiet lead-in. Only move
            # its left edge when sustained energy begins well inside it.
            if words and words[0]["end"]-words[0]["start"]>.65:
                a = round(words[0]["start"]*16000)
                n = (min(len(data),round(words[0]["end"]*16000))-a)//320
                if n>15:
                    rms = np.sqrt((data[a:a+n*320].reshape(-1,320)**2).mean(axis=1))/32768.
                    threshold = max(.006,min(.025,float(rms.max())*.09))
                    active = np.flatnonzero((rms[1:]>threshold)&(rms[:-1]>threshold))
                    if len(active) and 10<=active[0]<n-3:
                        words[0]["rawStart"] = words[0]["start"]
                        words[0]["start"] = (a+int(active[0])*320)/16000
            return group_words(words,first,len(pcm),model,info.language,query,"faster-whisper")
        except Exception as exc:
            raise ValueError("Offline Whisper recognition failed") from exc
    import vosk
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
    return group_words(words,first,len(pcm),model,language,query,"vosk")


def group_words(words,first,length,model,language,query,engine):
    cues, group = [], []
    for i, word in enumerate(words):
        a,b = (first+max(0,min(length,round(word[t]*RATE))) for t in ("start","end"))
        group.append(dict(text=word["word"], start_s=a/RATE, end_s=b/RATE,
                          source_samples=[a,b], confidence=word.get("conf")))
        if "rawStart" in word:
            group[-1].update(original_start_s=first/RATE+word["rawStart"],refinement="20 ms energy onset")
        if (len(group)>=10 or i+1==len(words) or words[i+1]["start"]-word["end"]>.36):
            line = " ".join(w["text"] for w in group)
            cues.append(dict(start_s=group[0]["start_s"], end_s=group[-1]["end_s"], text=line,
                             words=group, match=bool(query and query.casefold() in line.casefold())))
            group=[]
    # A decoder can stretch a handful of guessed words over a music loop.
    # Preserve the hypothesis for inspection without publishing it as a quote.
    withheld, accepted = [], []
    for cue in cues:
        spans = [w["end_s"]-w["start_s"] for w in cue["words"]]
        probs = [w["confidence"] for w in cue["words"] if w["confidence"] is not None]
        mean = sum(probs)/len(probs) if probs else None
        stretched = sum(dt>2. for dt in spans)
        if engine=="faster-whisper" and (stretched>=2 or (mean is not None and
                (mean<.2 or (stretched and mean<.6)))):
            withheld.append(dict(cue, reason="low word confidence or stretched alignment",
                                 meanConfidence=mean, stretchedWords=stretched))
        else:
            accepted.append(cue)
    cues = accepted
    return dict(status="available" if cues else "no_words", language=language, origin="machine",
                engine=engine, model=model.name, timing="estimated words", cues=cues, withheld=withheld,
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
        quote=html.escape(row["text"])
        voice=row.get("voice")
        if voice and voice.startswith("speaker_"):
            quote="<v "+html.escape(voice)+">"+quote+"</v>"
        lines += [stamp(max(0,row["start_s"]))+" --> "+stamp(row["end_s"]),quote,""]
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
