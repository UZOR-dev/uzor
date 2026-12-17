"""Compile a local studio-search snapshot into briefs and editable Studio studies.

    python -B atlas.py catalog.sqlite search "космос jungle"
    python -B atlas.py catalog.sqlite brief B01
    python -B atlas.py catalog.sqlite plan NEW_DIR
    python -B atlas.py catalog.sqlite study S047 MASTERS NEW.json

MASTERS contains <song>/score.json from uzor-studio --compose. Only locally
authored song and stage settings enter the score. Screenings, media paths,
lists and evidence stay in the separate plan. Nothing is downloaded.
"""
from pathlib import Path
import argparse
import csv
import hashlib
import json
import re
import sqlite3

PALETTES = {
    "sand":"182731 fff0cd e77644 86c8bc fffbf0",
    "leaf":"112824 f1edca ecab4d 95e4a5 f8fff5",
    "rose":"411f37 ffe3df e35f82 83cee4 fff2de",
    "surf":"0d2032 e4fbef fba554 6ce5de effffb",
    "sky":"132840 f3ead8 ff9750 7dc6fa f2faff",
    "slate":"141924 e9ded1 e0815f 78b8cf f1f4f8",
    "ice":"12283d dbf9ff 94d0fb 71e4d9 ffffff",
    "coal":"121215 f5eacf b93835 81939c f5f3ea",
    "pop":"290c44 ffe4f2 f64a9a 8af9cf fff6fa",
    "toy":"21182e fff293 ff576e 93cced fff8f2",
    "acid":"1a1424 f6ecd2 e5ff47 f6738a faf7fa",
    "dusk":"241a44 f8e1db f76d97 83d6ea fff6fe",
}
PALETTES = {k: ["#"+x for x in v.split()] for k,v in PALETTES.items()}
FEEDS = {tag:"desk/art/"+tag for tag in
         "morph scan pixel facets shaded laser terrain orbit road tach steps".split()}
FEEDS.update(chrome="desk/art/chrome3d",pads="desk/atelier/pads",keys="desk/atelier/synth",
             signal="desk/story/signal",echo="desk/story/echo",tide="desk/story/tide",
             field="desk/gallery/field/art",glyph="desk/gallery/glyph/art",
             code="desk/live/code",form="desk/form")
SONGS = {"relay":168,"stamp":144,"tide":96,"phase54":135,"volta16":160,"rally":125}

# Work packages from STUDIO-PROGRAM. These are entry points for an experiment,
# not a completion claim about an entire product family.
PROBES = {
    "B0":"director", "B1":"timeline", "B2":"director", "D0":"sample",
    "A1":"live/code", "A2":"atelier/pads", "A3":"live/dynamics", "A4":"atelier/synth",
    "V1":"timeline", "V2":"director", "V3":"cut/monitor", "G1":"form",
    "G2":"form", "G3":"art/morph", "H1":"analysis", "H2":"gallery/mix",
    "S1":"director",
}
SPECIFIC = {
    "Synthesis":"atelier/synth","Equalizers":"atelier/synth","Signals":"gallery/field",
    "Sample engines":"sample","Dynamics":"live/dynamics","Mixer":"gallery/mix",
    "Mixing":"gallery/mix","Pitch and harmony":"rack/roll","Scoring to film":"director",
    "Terminal":"live/code","Waves":"gallery/field","Geometry":"form","Flora":"story/tide",
    "Material":"form","Face and voice":"art/scan","Control":"director","Symbols":"gallery/glyph",
    "Camera":"story/signal","Object tracking":"art/scan","Storyboard":"director",
}
ROUTES = {
    "breaks":("relay","Chopped breaks and spaced calls"),
    "hard":("stamp","Synthetic clap, pitched bass and a timed stop"),
    "slow":("tide","Electric keys and sustained water ambience"),
    "acid":("phase54","Acid sequence with filter gestures"),
    "rally":("rally","House rhythm and road motion"),
    "groove":("rally","Prototype only. Write an independent syncopated rhythm section"),
    "dub":("tide","Prototype only. Add send automation and feedback control"),
    "trance":("phase54","Prototype only. Add a chord lift and a separate build"),
    "psy":("volta16","Prototype only. Design alternating bass and formant phrases"),
}
TRIALS = {
    "B01":("relay","story/signal","carrier, call, lock, reply"),
    "B02":("rally","art/road","engine lead-in, corner and exit"),
    "B03":("phase54","live/code","code, attack and filter reveal"),
    "B04":("tide","art/scan","empty line, incoming signal and response"),
    "B05":("tide","art/morph","original reaction rig with held eyeline"),
    "B06":("stamp","story/echo","one clap, duplication, dance and freeze"),
    "B07":("volta16","atelier/pads","kick, sampled bell and drifting turn"),
    "B08":("relay","art/scan","track a call and separate the reflected signal"),
    "B09":("relay","atelier/pads","select a WAV and compare the dry tail to the bus"),
    "B10":("stamp","director","move a cut, seek twice and compare the boundary"),
    "B11":("volta16","form","one curve through five finishes"),
    "B12":("stamp","story/echo","add word slices with a late punchline"),
    "B13":("tide","gallery/mix","blind comparison of a sparse break and keys"),
    "B14":("phase54","art/chrome3d","compare two edits without audience inference"),
    "B15":("tide","story/tide","one shot with a slow tide over quiet keys"),
    "B16":("relay","art/morph","reuse a shape inside a simulated device"),
}

def connect(path):
    db=sqlite3.connect(path.resolve().as_uri()+"?mode=ro",uri=True)
    db.row_factory=sqlite3.Row
    db.execute("PRAGMA query_only=ON")
    db.execute("PRAGMA trusted_schema=OFF")
    return db

def load_routes(path):
    result={}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        if line.startswith("#") or not line.strip():
            continue
        key,song,shape,finish,palette,timeline,probe=line.split(maxsplit=6)
        if key in result or not re.fullmatch(r"S[0-9]{3}",key) or song not in SONGS:
            raise ValueError(f"invalid or duplicate route {key}")
        result[key]=dict(song=song,shape=shape,finish=finish,palette=PALETTES[palette],
                         feeds=[FEEDS[tag] for tag in timeline.split(",")],test=probe)
    return result

def one(db,query,*args):
    row=db.execute(query,args).fetchone()
    if row is None:
        raise ValueError(f"unknown reference {args[0]}")
    return dict(row)

def search(db,query,limit):
    terms=re.findall(r"[^\W_]+",query,flags=re.UNICODE)
    if not terms:
        raise ValueError("type at least one word")
    match=" AND ".join('"'+w+'"' for w in terms[:12])
    return [dict(r) for r in db.execute("""SELECT f.id,f.kind,f.title,n.basis,n.trace,n.source,
        d.filename FROM find(?) AS f JOIN node n ON n.id=f.id LEFT JOIN delivery d ON d.id=f.id
        ORDER BY f.kind='batch' DESC, f.rank LIMIT ?""",(match,limit))]

def brief(db,key):
    item=one(db,"SELECT id,title,kind,basis,trace,source,packet FROM node WHERE id=?",key)
    packet=json.loads(item.pop("packet"))
    item["evidence"]=packet.get("note")
    item["media"]=packet.get("media",[])
    item["links"]=[dict(r) for r in db.execute(
        "SELECT rel,dst,basis,trace,proof FROM edge WHERE src=? ORDER BY rel,dst LIMIT 80",(key,))]
    if item["kind"]=="batch":
        source,feed,trial=TRIALS[key]
        item["proposal"]=dict(song=source,feed="desk/"+feed,trial=trial,
            status="authored" if key in ("B01","B06","B11","B15") else "exercise")
        item["windows"]=[dict(x) for x in db.execute("""SELECT s.*,m.aligned,m.shift_p95
            FROM edge e JOIN sample s ON s.id=e.dst LEFT JOIN raw_mix_sync m
            ON m.window_id=substr(s.id,3) WHERE e.src=? AND e.rel='includes' ORDER BY s.id""",(key,))]
    if item["kind"]=="style":
        item["context"]=one(db,"SELECT * FROM raw_styles WHERE code=?",key)
        item["edit"]=one(db,"SELECT * FROM raw_edit_style_index WHERE style_id=?",key)
    return item

def proposal(db,key,directions):
    proof=brief(db,key)
    style=proof["context"]
    edit=proof["edit"]
    spec=directions[key]
    return dict(style=key,title=style["style"],family=style["family"],status="study",
        origin=proof["source"],basis=proof["basis"],trace=proof["trace"],
        edit=edit["window_id"],relation=edit["relation"],principle=style["principle"],
        referenceGenre=style["genre"],referenceBpm=style["bpm"],bpmBasis=style["basis"],
        motion=int(style["editorial_motion_1_5"]),spacing=style["edit_spacing_in_pulses"],
        authoredBpm=SONGS[spec["song"]],**spec)

def study(template,plan):
    # The source clock and the authored tempo stay coupled. References can
    # suggest an edit density but can never silently retime audio.
    song=plan["song"]
    if template["composer"]["song"]!=song or template["bpm"]!=SONGS[song]:
        raise ValueError("master does not match the selected recipe")
    if template.get("bank") or template.get("film") or template.get("kit"):
        raise ValueError("use a clean master, without embedded media")
    score={k:template[k] for k in ("version","bars","bpm","fps","composer","performance","rowLabels")}
    code=plan["style"]
    motion=plan["motion"]
    seed=int(code[1:])
    score.update(title="STUDY  /  "+code,durationSamples=480000,
        desk=dict(start="desk/director",voice=1,channel=3,ripple=True),
        form=dict(shape=plan["shape"],finish=plan["finish"],light="score",size="hero"),
        director=dict(batch=code,styles=[code],palette=plan["palette"],route=song))
    score["composer"]=dict(score["composer"],tone=round(0.74+0.086*motion,3),
                           drive=round(0.82+0.063*motion,3),seed=seed*3779+SONGS[song])
    score["live"]=dict(orbit=round(0.33+seed%13*0.024,3),energy=0.13+0.147*motion,
        comp="optical" if motion<3 else "vca",threshold=0.76,ratio=0.26,attack=0.72,release=0.42)
    beats=SONGS[song]/6
    step=float(plan["spacing"] or max(2,7-motion))
    feeds=plan["feeds"]
    count=1 if len(feeds)==1 else max(3,min(7,round(beats/step)))
    marks=[0]+[round(j*beats/count/step)*step for j in range(1,count)]+[beats]
    if min(b-a for a,b in zip(marks,marks[1:]))<0.5:
        marks=[round(j*beats/count*2)/2 for j in range(count)]+[beats]
    shots=[]
    for i,(a,b) in enumerate(zip(marks,marks[1:])):
        feed=feeds[i%len(feeds)]
        shot=dict(id="cue"+str(i),caption=feed.split("/")[-1].upper()+"  /  "+str(i+1),
                  box=[0,0,1,1],beats=[a,b],feed=feed)
        if code in ("S032","S039","S040","S065","S082") and i==1:
            shot["fx"]="glitch" if code in ("S040","S082") else "crush"
        shots.append(shot)
    score["stage"]=dict(paper=plan["palette"][0],children=shots)
    return score

def dump(path,item):
    with path.open("x",encoding="utf-8") as f:
        json.dump(item,f,ensure_ascii=False,indent=2)
        f.write("\n")

def sheet(path,items):
    with path.open("x",encoding="utf-8-sig",newline="") as f:
        writer=csv.DictWriter(f,fieldnames=list(items[0]))
        writer.writeheader()
        for row in items:
            out={}
            for key,v in row.items():
                text=" | ".join(v) if isinstance(v,list) else str(v if v is not None else "")
                out[key]="'"+text if text.lstrip().startswith(("=","+","-","@")) else text
            writer.writerow(out)

def plan_all(db,catalog,directions,folder,masters):
    all_ids={x[0] for x in db.execute("SELECT id FROM node WHERE kind='style'")}
    if all_ids!=set(directions):
        raise ValueError(f"style coverage differs: {sorted(all_ids.symmetric_difference(directions))}")
    styles=[proposal(db,k,directions) for k in sorted(all_ids)]
    packets=[brief(db,k) for k in TRIALS]
    info=[dict(r) for r in db.execute("SELECT kind,COUNT(*) AS items FROM node GROUP BY kind ORDER BY kind")]
    probes=[]
    authority=catalog.parent.parent/"STUDIO-COVERAGE.csv"
    if authority.is_file():
        with authority.open(encoding="utf-8-sig") as f:
            for row in csv.DictReader(f):
                probe=SPECIFIC.get(row["family"],PROBES.get(row["work_package"]))
                if probe is None:
                    raise ValueError("unmapped work package "+row["work_package"])
                probes.append(dict(**row,entryFeed="desk/"+probe,status="reference"))
    index=[dict(r) for r in db.execute("""SELECT n.id,n.kind,n.title,n.basis,n.trace,n.source,d.filename
             FROM delivery d JOIN node n ON n.id=d.id ORDER BY n.id""")]
    routes=[dict(id=k,song=s,trial=trial,sets=" ".join(x[0] for x in db.execute(
        "SELECT from_id FROM raw_mix_links WHERE relation='production_group' AND to_id=? ORDER BY 1",(k,))))
        for k,(s,trial) in ROUTES.items()]
    digest=hashlib.sha256(catalog.read_bytes()).hexdigest()
    stats=dict(snapshot=digest,nodes=sum(r["items"] for r in info),edges=db.execute("SELECT COUNT(*) FROM edge").fetchone()[0],
        styles=len(styles),packets=len(index),references=len(probes),briefs=len(packets),routes=len(routes),
        studies=len(styles) if masters else 0)
    scores={}
    if masters:
        source={song:json.loads((masters/song/"score.json").read_bytes()) for song in SONGS}
        for v in styles:
            scores[v["style"]]=study(source[v["song"]],v)
    folder.mkdir()
    for name,data in [("styles",styles),("routes",routes),("packets",index),("inventory",info),("interfaces",probes)]:
        if data:
            sheet(folder/(name+".csv"),data)
    dump(folder/"batches.json",packets)
    dump(folder/"summary.json",stats)
    if scores:
        (folder/"Studies").mkdir()
        for k,v in scores.items():
            dump(folder/"Studies"/(k+".json"),v)
    return stats

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("catalog",type=Path)
    sub=parser.add_subparsers(dest="op",required=True)
    by_words=sub.add_parser("search")
    by_words.add_argument("query")
    by_words.add_argument("--limit",type=int,choices=range(1,51),default=6)
    sub.add_parser("brief").add_argument("key")
    all_items=sub.add_parser("plan")
    all_items.add_argument("folder",type=Path)
    all_items.add_argument("--masters",type=Path)
    single=sub.add_parser("study")
    single.add_argument("key")
    single.add_argument("masters",type=Path)
    single.add_argument("output",type=Path)
    args=parser.parse_args()
    try:
        db=connect(args.catalog)
        directions=load_routes(Path(__file__).with_name("presets")/"cuts"/"directions.txt")
        if args.op=="search":
            result=search(db,args.query,args.limit)
        elif args.op=="brief":
            result=brief(db,args.key)
        elif args.op=="study":
            result=proposal(db,args.key,directions)
            template=json.loads((args.masters/result["song"]/"score.json").read_bytes())
            dump(args.output,study(template,result))
        else:
            result=plan_all(db,args.catalog,directions,args.folder,args.masters)
        print(json.dumps(result,ensure_ascii=False,indent=2))
    except (OSError,ValueError,KeyError,sqlite3.Error) as error:
        parser.error(str(error))

if __name__=="__main__":
    main()
