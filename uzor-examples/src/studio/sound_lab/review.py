"""Build a self-contained offline audition sheet. Audio stays local to the reviewer."""
import base64
import json
from pathlib import Path
import numpy as np
from scipy import signal
import bank
from fixtures import RATE, load, read_pcm, mono_file
from sources import write_json, digest


def encode(pcm):
    if pcm.min() < -32768 or pcm.max()>32767:
        raise ValueError("Clipping in review data")
    return base64.b64encode(pcm.astype("<i2").tobytes()).decode()


def heat(pcm):
    x = pcm.mean(1)/32768.
    f,_,z = signal.stft(x,RATE,nperseg=1920,noverlap=960)
    hz = np.geomspace(9000,90,128)
    bins = np.rint(hz/f[1]).astype(int)
    db = 20*np.log10(abs(z[bins])+1e-10)
    data = np.clip((db+85)*255/65,0,255).astype("u1")
    return base64.b64encode(data.tobytes()).decode(),z.shape[1]


def review(root,out):
    data = dict(cases=[],catalog=[])
    folder = root.parent/"Library/Sessions/Bank"
    catalog = bank.index(folder)
    catalog.update(root=str(folder),generator="originals.py",usage="local audition only",
                   license="no explicit distribution grant verified",training=False)
    for row in catalog["files"]:
        if not row.get("oneShotHeader"):
            continue
        path = folder/row["path"]
        y = mono_file(path)
        peak = max(1e-9,abs(y).max())
        row["monoPeak"] = float(peak)
        row["monoRmsDb"] = float(10*np.log10(1e-12+np.mean(y*y)))
        row["peakSample48k"] = int(abs(y).argmax())
        row["fingerprint"] = "sha256:"+row["sha256"]
        if path.stem not in ("cobalt","dust","knock","pearl","reed","snap","steam","tinsel"):
            continue
        preview = np.rint(y*min(.68/peak,1.)*32767)
        data["catalog"].append(dict(name=path.stem,frames=len(y),info=row["path"]+" · "+row["sha256"][:12],
                                    pcm=encode(np.column_stack([preview,preview]))))
    write_json(out/"catalog.json",catalog)
    def case(name,title,src,origin,layers,markers,focus,note,speech=False):
        pcm = read_pcm(src)
        if not np.array_equal(sum(layer[3] for layer in layers),pcm):
            raise ValueError("Preview does not reconstruct PCM")
        rows = [dict(id=k,title=label,caption=caption,pcm=encode(y)) for k,label,caption,y in layers]
        spectrum,count = heat(pcm)
        data["cases"].append(dict(id=name,title=title,hash=digest(src.read_bytes()),size=len(pcm),origin=origin,
            original=encode(pcm),layers=rows,spectrum=spectrum,columns=count,speech=speech,
            markers=markers,focus=focus,note=note,focusText="Два акцента" if speech else "Пересечение"))
    titles = {"speaker_1":"Голос A","speaker_2":"Голос B","candidate_1":"Голос B ?",
              "repeat":"Музыка ?","residual":"Остаток","alert":"Сигнал"}
    for key,label in [("with","01 · Микс с сигналом"),("without","02 · Микс без сигнала"),("Probe","03 · VOD / 02:16:22")]:
        directory = out/key
        idx = load(directory/"map.json")
        origin = idx["sourceSample"]
        tracks = [(r["id"],titles.get(r["id"],r["id"]),f'{r["rmsDbfs"]:.1f} dBFS',read_pcm(directory/r["file"]))
                  for r in idx["tracks"]]
        markers = [dict(a=r["sourceSample"]-origin,b=r["endSample"]-origin,label="Два голоса ?",color="#81e7d0")
                   for r in idx["overlap"]]
        focus = ([max(0,markers[0]["a"]-14400),min(idx["endSample"]-origin,markers[0]["b"]+14400)]
                 if markers else [0,idx["endSample"]-origin])
        markers.extend(dict(a=r["sourceSample"]-origin,b=r["endSample"]-origin,label="Сигнал ?",color="#ffbd75")
                       for r in idx["events"])
        note = ("На пересечении слышна утечка между голосами. Эталонных дорожек у VOD нет." if key=="Probe" else
                "Мелодия повторяется каждые 1,8 с. В музыкальной дорожке слышен фрагмент речи. Метка B локальна.")
        case(key,label,Path(idx["original"]),origin,tracks,markers,focus,note)
    d = out/"Speech"
    before,after = [load(d/(k+"-phrase.json")) for k in ("ru","after")]
    markers = [dict(a=r["sourceSample"],b=r["endSample"],label="Пауза",color="#ffb378") for r in before["pauses"]]
    dry = read_pcm(d/"before.wav")
    edit = read_pcm(d/"after.wav")-dry
    morph = read_pcm(d/"morph.wav")-dry-edit
    case("Speech","04 · Подача и тембр",d/"morph.wav",0,
         [("dry","До","исходная запись",dry),("difference","Интонация","разность PCM",edit),
          ("timbre","Тембр","огибающая +2 пт",morph)],
         markers,[100800,230400],"«До правки» вернёт исходную речь. Выключи тембр кнопкой M, чтобы услышать только правку подачи.",True)
    data["speech"] = dict(words=before["words"],nuclei=before["nuclei"],
                          before=[[p["sample"],p["st"]] for p in before["curve"]],
                          after=[[p["sample"],p["st"]] for p in after["curve"]])
    layout = Path(__file__).with_name("review.html").read_text(encoding="utf-8")
    payload = json.dumps(data,ensure_ascii=False,separators=(",",":"),allow_nan=False).replace("<","\\u003c")
    (out/"Listen.html").write_text(layout.replace("__INLINE_DATA__",payload),encoding="utf-8")
