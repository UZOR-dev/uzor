"""Cross-body solid interference on the flat 138-node rolling fixture."""
from pathlib import Path
import hashlib
import itertools
import json
import sys

import manifold3d as mf
import numpy as np

from inspect_glb import read, require


def group(i):
    if i < 25:
        return "chassis"
    if i < 30:
        return str((70,75,90,94,109)[i-25])
    if i < 70:
        return "70" if (i//10)%2 else "109"
    if i < 114:
        return str(max(j for j in (70,75,90,94,109) if j<=i))
    return "wing" if i < 132 else "rod"


class Assembly:
    def __init__(self,path):
        self.path = path
        doc,body = read(path)
        self.doc,self.body = doc,body
        require(len(doc["animations"]) == 1 and len(doc["nodes"]) == 139, "Wrong rolling fixture")
        require(doc["nodes"][0]["scale"] == [0.05]*3, "Unexpected scale")

        def values(idx):
            a = doc["accessors"][idx]
            view = doc["bufferViews"][a["bufferView"]]
            require("byteStride" not in view and "sparse" not in a, "Unsupported buffer layout")
            dtype = {5123:"<u2",5125:"<u4",5126:"<f4"}[a["componentType"]]
            width = {"SCALAR":1,"VEC3":3,"VEC4":4}[a["type"]]
            start = view.get("byteOffset",0)+a.get("byteOffset",0)
            return np.frombuffer(body,dtype,a["count"]*width,start).reshape(-1,width)

        track = {}
        clip = doc["animations"][0]
        self.times = values(clip["samplers"][0]["input"]).flatten()
        for chan in clip["channels"]:
            s = clip["samplers"][chan["sampler"]]
            require(np.array_equal(values(s["input"]).flatten(),self.times), "Unequal clocks")
            target = chan["target"]
            track[target["node"],target["path"]] = values(s["output"]).astype(float)
        self.solids,self.transforms,self.bounds,self.names = {},{},{},{}
        for i,node in enumerate(doc["nodes"][1:],1):
            require(node["name"].endswith(f" {i:03}") and "scale" not in node, "Unexpected node")
            self.names[i] = node["name"]
            prim = doc["meshes"][node["mesh"]]["primitives"][0]
            xyz = values(prim["attributes"]["POSITION"]) * 50
            idx = values(prim["indices"]).reshape(-1,3).astype(np.uint32)
            solid = mf.Manifold(mf.Mesh(xyz,idx).merge())
            require(solid.status()==mf.Error.NoError and solid.volume()>0, f"Bad solid {i}")
            self.solids[i] = solid
            # All contacts are invariant under the common parent translation.
            p = track[i,"translation"]*50
            rot = track[i,"rotation"]
            x,y,z,w = (rot/np.linalg.norm(rot,axis=1,keepdims=True)).T
            R = np.asarray([
                [1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)],
                [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)],
                [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)],
            ]).transpose(2,0,1)
            self.transforms[i] = np.concatenate((R,p[:,:,None]),axis=2)
            lo,hi = xyz.astype(float).min(axis=0),xyz.astype(float).max(axis=0)
            centre = p + R @ ((hi+lo)/2)
            radius = np.abs(R) @ ((hi-lo)/2)
            self.bounds[i] = (centre-radius,centre+radius)

    def place(self,i,k):
        return self.solids[i].transform(self.transforms[i][k])

    def bonds(self):
        # A spanning tree of positive common volumes witnesses connectivity
        # of each bonded union. Merely touching bounding boxes is insufficient.
        components = {i:{i} for i in self.solids}
        edges = []
        for i,j in itertools.combinations(self.solids,2):
            if group(i)!=group(j) or components[i] is components[j]:
                continue
            a,b = self.bounds[i],self.bounds[j]
            if np.any(a[1][0]<b[0][0]) or np.any(b[1][0]<a[0][0]):
                continue
            joint = self.place(i,0)^self.place(j,0)
            require(joint.status()==mf.Error.NoError,f"Bad bond test at {i} {j}")
            volume = joint.volume()
            if volume>1e-6:
                connected = components[i]|components[j]
                for k in connected:
                    components[k] = connected
                edges.append({"nodes":[i,j],"volume_mm3":volume})
        clusters = {tuple(sorted(v)) for v in components.values()}
        return {"components":sorted(clusters),"witnesses":edges}

    def inspect(self,stride,distances=False):
        require(stride>0 and len(self.times)==801,"Wrong sampling domain")
        samples = np.arange(0,len(self.times),stride)
        count = exact = 0
        pairs = []
        threshold = 1e-6
        search = 0.2 if distances else 0.0
        gears = {(70,75),(75,90),(90,94),(94,109)}
        for a,b in itertools.combinations(self.solids,2):
            if group(a)==group(b):
                continue
            count += 1
            lo,hi = self.bounds[a]
            low,high = self.bounds[b]
            candidates = samples[np.all(np.maximum(lo,low) <= np.minimum(hi,high)+search+1e-6,axis=1)[samples]]
            if not len(candidates):
                continue
            exact += len(candidates)
            volumes = []
            gaps = []
            for k in candidates:
                left,right = self.place(a,k),self.place(b,k)
                if distances:
                    gap = left.min_gap(right,search)
                    require(np.isfinite(gap) and gap>=0,f"Invalid gap {a} {b} {k}")
                    gaps.append(gap)
                common = left ^ right
                require(common.status()==mf.Error.NoError,f"Boolean failed {a} {b} {k}")
                v = common.volume()
                require(np.isfinite(v) and v >= -1e-9, f"Invalid volume {a} {b} {k}")
                volumes.append(max(0.0,v))
            peak = int(np.argmax(volumes))
            hits = int(np.count_nonzero(np.array(volumes)>threshold))
            pairs.append({"nodes":[a,b],"names":[self.names[a],self.names[b]],
                          "candidates":len(candidates),"overlaps":hits,
                          "gear_contact":(a,b) in gears,
                          "min_gap_mm":min(gaps) if distances else None,
                          "gap_sample":int(candidates[np.argmin(gaps)]) if distances else None,
                          "peak_mm3":volumes[peak],"peak_sample":int(candidates[peak])})
        return {"source":self.path.name,"sha256":hashlib.sha256(self.path.read_bytes()).hexdigest(),
                "gap_search_mm":search,"bonds":self.bonds(),
                "assemblies":{g:[i for i in self.solids if group(i)==g] for g in sorted(set(map(group,self.solids)))},
                "scope":"common volume across distinct rigid groups at sampled poses",
                "threshold_mm3":threshold,"samples":len(samples),"cross_body_pairs":count,
                "pair_samples":count*len(samples),"booleans":exact,
                "overlap_pairs":sum(p["overlaps"]>0 for p in pairs),"pairs":pairs}


if __name__=="__main__":
    scene = Assembly(Path(sys.argv[1]))
    fitted = sys.argv[4:]==["--verify-fit"]
    report = scene.inspect(int(sys.argv[3]),fitted)
    Path(sys.argv[2]).write_text(json.dumps(report,indent=2),encoding="utf-8")
    print({k:v for k,v in report.items() if k not in ("pairs","assemblies","bonds")})
    print("Bonded components",len(report["bonds"]["components"]))
    for p in report["pairs"]:
        if p["overlaps"]:
            print(p["names"],p["overlaps"],p["peak_mm3"],p["peak_sample"])
    if fitted:
        closest = min((p for p in report["pairs"] if not p["gear_contact"]),key=lambda p:p["min_gap_mm"])
        print("Closest pair outside gear contact",closest)
        require(report["samples"]==801 and report["overlap_pairs"]==0,"Interference or missing poses")
        require(closest["min_gap_mm"]>=0.09,"Insufficient trial clearance")
        require(len(report["bonds"]["components"])==len(report["assemblies"]),"Disconnected rigid group")
