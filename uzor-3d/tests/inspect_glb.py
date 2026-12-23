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


def inspect(path, original):
    doc, body = read(path)
    ref, raw = original
    require(len(doc["animations"]) == 4 and body.startswith(raw), "Lost source data")
    require(doc["animations"][:3] == ref["animations"], "Authored animation changed")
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
    results = []
    for clip_index in (0,3):
        clip = doc["animations"][clip_index]
        track = {}
        clock = None
        for chan in clip["channels"]:
            node = chan["target"]["node"]
            if node not in solids:
                continue
            sampler = clip["samplers"][chan["sampler"]]
            t = values(sampler["input"]).flatten()
            if clock is None:
                clock = t
            require(np.array_equal(clock,t), "Mismatched sample clocks")
            v = values(sampler["output"]).astype(float)
            require(len(v) == len(t) and np.isfinite(v).all(), "Invalid channel")
            track[node,chan["target"]["path"]] = v
        require(len(clock) == (115 if clip_index == 0 else 101), "Missing poses")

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
        for k in range(len(clock)):
            shapes = [place(i,k) for i in ids]
            volumes.append([overlap(a,b) for a,b in zip(shapes,shapes[1:])])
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
    return {"file":path.name, "sha256":hashlib.sha256(path.read_bytes()).hexdigest(), "clips":results}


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
    main(Path(sys.argv[1]),Path(sys.argv[2]))
