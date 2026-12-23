"""Independent, optional check of the two local scene proofs with Manifold.
Reads just the flat, embedded, non-sparse GLB fixture emitted by scene.rs.
The input motion is prescribed by each clip. No dynamics run in this test.
"""

import hashlib
import json
from pathlib import Path
import struct
import sys

import manifold3d as mf
import numpy as np


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    data = path.read_bytes()
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", data)
    require((magic, version, size, kind) == (b"glTF", 2, len(data), b"JSON"), "Invalid GLB")
    doc = json.loads(data[20:20+length])
    size, kind = struct.unpack_from("<I4s", data, 20+length)
    body = data[28+length:]
    require(len(body) == size and kind == b"BIN\0", "Missing BIN")
    return doc, body


def inspect(path, original, rolling=None):
    doc, body = read(path)
    ref, raw = original
    require(body.startswith(raw), "Lost source data")
    if rolling is None:
        require(len(doc["animations"]) == 4, "Missing source animation")
        require(doc["animations"][:3] == ref["animations"], "Authored animation changed")
    else:
        require(len(doc["animations"]) == 1, "Ambiguous rolling animation")
    require(doc["nodes"][0]["scale"] == [0.05]*3, "Wrong scene scale")
    scale = doc["nodes"][0]["scale"][0] * 1000
    lookup = {n["name"]: i for i, n in enumerate(doc["nodes"])}
    ids = [lookup[f"Gear {k:03}"] for k in (70,75,90,94,109)]
    axle = lookup["Axle 025"]

    def values(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        require("byteStride" not in view and "sparse" not in a, "Unsupported buffer layout")
        dtype = {5123:"<u2",5125:"<u4",5126:"<f4"}[a["componentType"]]
        width = {"SCALAR":1,"VEC3":3,"VEC4":4}[a["type"]]
        start = view.get("byteOffset",0) + a.get("byteOffset",0)
        return np.frombuffer(body, dtype, a["count"]*width, start).reshape((-1,width))

    def solid(node):
        prim = doc["meshes"][doc["nodes"][node]["mesh"]]["primitives"][0]
        xyz = values(prim["attributes"]["POSITION"]) * scale
        indices = values(prim["indices"]).reshape((-1,3)).astype(np.uint32)
        mesh = mf.Manifold(mf.Mesh(xyz, indices).merge())
        require(mesh.status() == mf.Error.NoError and mesh.volume() > 0, "Invalid gear or shaft")
        return mesh

    solids = {i:solid(i) for i in ids+[axle]}
    if rolling is not None:
        for i in [26,27,28,29,31,41,51,61]:
            solids[i] = solid(i)
    results = []
    verification = {}
    for clip_index in ((0,3) if rolling is None else (0,)):
        clip = doc["animations"][clip_index]
        track = {}
        clock = None
        for chan in clip["channels"]:
            node = chan["target"]["node"]
            if rolling is None and node not in solids:
                continue
            sampler = clip["samplers"][chan["sampler"]]
            t = values(sampler["input"]).flatten()
            if clock is None:
                clock = t
            require(np.array_equal(clock,t), "Mismatched sample clocks")
            v = values(sampler["output"]).astype(float)
            require(len(v) == len(t) and np.isfinite(v).all(), "Invalid channel")
            track[node,chan["target"]["path"]] = v
        if rolling is None:
            require(len(clock) == (115 if clip_index == 0 else 101), "Missing poses")
        else:
            verification = check_rolling(clock,track,rolling,scale)

        def place(i, k):
            xyz = track[i,"translation"][k] * scale
            q = track[i,"rotation"][k]
            require(abs(np.linalg.norm(q)-1) < 1e-5, "Invalid quaternion")
            x,y,z,w = q / np.linalg.norm(q)
            return solids[i].transform(np.array([
                [1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w), xyz[0]],
                [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w), xyz[1]],
                [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y), xyz[2]],
            ]))

        def overlap(a,b):
            common = a ^ b
            require(common.status() == mf.Error.NoError, "Boolean failed")
            volume = common.volume()
            require(np.isfinite(volume) and volume >= -1e-9, "Invalid overlap volume")
            return max(0.0,volume)

        volumes = []
        gaps = []
        for k in range(len(clock)):
            shapes = [place(i,k) for i in ids]
            volumes.append([overlap(a,b) for a,b in zip(shapes,shapes[1:])])
            if rolling is not None:
                gaps.append([a.min_gap(b,0.2) for a,b in zip(shapes,shapes[1:])])
        if rolling is not None:
            gap = np.asarray(gaps)
            require(np.isfinite(gap).all() and np.all(gap>=0), "Invalid surface distance")
            joints = list(zip(range(25,30),ids)) + [(25,31),(25,51),(29,41),(29,61)]
            fixed = [{"nodes":[a,b],"volume_mm3":overlap(place(a,0),place(b,0)),
                      "gap_mm":place(a,0).min_gap(place(b,0),1.0)} for a,b in joints]
            verification.update({
                "fixed_joints_first_pose":fixed,
                "gap_search_limit_mm":0.2,"near_contact_mm":0.0001,
                "near_contact_forward":(gap[:400]<=0.0001).sum(axis=0).tolist(),
                "near_contact_reverse":(gap[400:800]<=0.0001).sum(axis=0).tolist(),
                "surface_gaps_mm":gaps,
            })
        data = np.array(volumes)
        hit = np.argwhere(data > 1e-6)
        results.append({
            "clip": clip["name"], "samples": len(clock), "pair_samples": int(data.size),
            "pairs": list(zip(ids,ids[1:])), "threshold_mm3":1e-6,
            "first_above_threshold": hit[0].tolist() if len(hit) else None,
            "above_threshold": len(hit), "maximum_mm3": float(data.max()),
            "minimum_mm3": float(data.min()), "common_volumes_mm3":volumes,
            "axle_gear_025_070_first_mm3":overlap(place(axle,0),place(ids[0],0)),
        })
    return {"file":path.name, "sha256":hashlib.sha256(path.read_bytes()).hexdigest(),
            "clips":results, **verification}


def check_rolling(clock, track, take, scale):
    """Verify exported transforms independently of the Rust URX playback."""
    frames = take["frames"]
    require(len(clock) == len(frames) == 801 and len(track) == 277, "Missing transforms")
    require(np.max(np.abs(clock - np.arange(801)/100)) < 1e-6, "Unexpected clock")
    x = np.array([s["x_mm"] for s in frames])
    carriage = track[0,"translation"][:,0]*1000
    require(np.max(np.abs(carriage-x)) < 2e-5, "Incorrect carriage translation")
    angles = np.array([[p[1] for p in s["pose"]["angles_rad"]] for s in frames])
    links = [s["pose"]["links"] for s in frames]
    rocker = np.array([p["rocker_rad"] for p in links])
    pin_error = 0.0
    phase_error = 0.0
    axis_error = 0.0
    for i in range(1,139):
        q = track[i,"rotation"]
        require(np.max(np.abs(1-np.linalg.norm(q,axis=1))) < 1e-5, "Invalid rotation")
        require(np.all((q[1:]*q[:-1]).sum(axis=1)>0), "Discontinuous quaternions")

    def rotation(i):
        q = track[i,"rotation"]
        return np.unwrap(2*np.arctan2(q[:,2],q[:,3]))

    for i,k in enumerate([70,75,90,94,109]):
        p = track[k,"translation"][:,:2]*scale
        axis_error = max(axis_error,float(np.max(np.abs(p[:,0] + carriage - x - (i-2)*32))),
                         float(np.max(np.abs(p[:,1]-25))))
        phase_error = max(phase_error,float(np.max(np.abs(rotation(k)-angles[:,i]))))
    for tyre,i in [(30,0),(50,0),(40,4),(60,4)]:
        phase_error = max(phase_error,float(np.max(np.abs(rotation(tyre)-angles[:,i]))))
        p = track[tyre,"translation"][:,:2]*scale
        axis_error = max(axis_error,float(np.max(np.abs(p[:,0]+carriage-x-(i-2)*32))),
                         float(np.max(np.abs(p[:,1]-25))))
    for wing in [114,123]:
        phase_error = max(phase_error,float(np.max(np.abs(rotation(wing)-rocker))))
    for node,key in [(132,"crank_pin_mm"),(136,"rocker_pin_mm")]:
        a = np.array([p[key] for p in links])
        a[:,0] += x-carriage
        pin_error = max(pin_error,float(np.max(np.linalg.norm(a-track[node,"translation"][:,:2]*scale,axis=1))))
    require(max(axis_error,pin_error)<1e-4 and phase_error<3e-6, "Motion differs from the solver")
    return {"channels":len(track),"max_pin_error_mm":pin_error,
            "max_phase_error_rad":phase_error,"max_axis_error_mm":axis_error}


def main(folder, source):
    original = read(source)
    baseline = inspect(folder/"Paperwing-ideal.glb", original)
    candidate = inspect(folder/"Paperwing-trial.glb", original)
    result = {
        "scope":"common volume on sampled GLB meshes in mm, four adjacent pairs only",
        "source_sha256":hashlib.sha256(source.read_bytes()).hexdigest(),
        "baseline":baseline, "candidate":candidate,
    }
    (folder/"solid-intersections.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
    for record in (baseline,candidate):
        for clip in record["clips"]:
            print(record["file"], clip["clip"], clip["above_threshold"], clip["pair_samples"],
                  clip["maximum_mm3"], clip["axle_gear_025_070_first_mm3"])
    require(all(c["above_threshold"] == c["pair_samples"] for c in baseline["clips"]), "Baseline mismatch")
    require(all(c["above_threshold"] == 0 for c in candidate["clips"]), "Trial still intersects")


if __name__ == "__main__":
    directory, asset = Path(sys.argv[1]), Path(sys.argv[2])
    if sys.argv[3:] in (["--rolling"],["--fitted"]):
        take = json.loads((directory/"roll-25.json").read_text(encoding="utf-8"))
        name = "Paperwing-fit.glb" if sys.argv[3]=="--fitted" else "Paperwing-rolling.glb"
        result = inspect(directory/name,read(asset),take)
        (directory/"rolling-solids.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
        clip = result["clips"][0]
        print({k:v for k,v in result.items() if k not in ("clips","surface_gaps_mm")})
        print({k:v for k,v in clip.items() if k != "common_volumes_mm3"})
        require(clip["above_threshold"]==0, "Excess common volume in generated tooth meshes")
        require(all(v["volume_mm3"]<=1e-6 for v in result["fixed_joints_first_pose"]),
                "Interference at an axle")
        require(min(result["near_contact_forward"]+result["near_contact_reverse"])>0,
                "Missing contact in at least one direction")
    else:
        main(directory,asset)
