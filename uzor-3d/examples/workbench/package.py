"""Pack the supplied Paperwing edition, fitted solids and local Rust bindings.

The two presentation clips are read from the artist's GLB. The rolling
animation is intentionally excluded. The runtime has no filesystem or CDN.
"""
import argparse
import base64
import gzip
import json
from pathlib import Path
import struct
import subprocess


class Asset:
    def __init__(self, path):
        data = path.read_bytes()
        magic, version, length, size, kind = struct.unpack_from("<4sIII4s", data)
        assert (magic, version, length, kind) == (b"glTF", 2, len(data), b"JSON")
        self.doc = json.loads(data[20:20+size])
        self.binary = memoryview(data)[28+size:]
        assert len(self.doc["nodes"]) == 139
        assert self.doc["nodes"][0]["scale"] == [0.05]*3

    def rows(self, index, shape, component=5126):
        a = self.doc["accessors"][index]
        v = self.doc["bufferViews"][a["bufferView"]]
        assert a["type"] == shape and a["componentType"] == component and "byteStride" not in v
        offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        stride = {"SCALAR": 4, "VEC3": 12, "VEC4": 16}[shape]
        return self.binary[offset:offset+stride*a["count"]]

    def track(self, name, count):
        clip, = (c for c in self.doc["animations"] if c["name"] == name)
        out = {}
        for channel in clip["channels"]:
            key = channel["target"]
            sampler = clip["samplers"][channel["sampler"]]
            assert sampler.get("interpolation", "LINEAR") == "LINEAR"
            times = self.rows(sampler["input"], "SCALAR")
            assert len(times) == count*4 and all(abs(t-i/25) < 1e-5 for i, (t,) in
                                                 enumerate(struct.iter_unpack("<f", times)))
            shape = {"translation": "VEC3", "rotation": "VEC4"}[key["path"]]
            out[key["node"], key["path"]] = self.rows(sampler["output"], shape)
        return out


def anchor(i):
    if 25 <= i <= 29:
        return [70, 75, 90, 94, 109][i-25]
    if 30 <= i <= 39 or 50 <= i <= 59 or 70 <= i <= 74:
        return 70
    if 40 <= i <= 49 or 60 <= i <= 69 or 109 <= i <= 113:
        return 109
    if 75 <= i <= 89:
        return 75
    if 90 <= i <= 93:
        return 90
    if 94 <= i <= 108:
        return 94
    if 114 <= i <= 131:
        return 2
    if 132 <= i <= 138:
        return 1
    return 0


def geometry(original, fitted, setup):
    out = bytearray(b"PW01")
    assemble = original.track("Assemble", 253)
    separate = original.track("Separate", 144)
    doc = fitted.doc
    assert doc["asset"]["extras"]["angular_width_fraction"] == 0.91
    bands = {b["shaft"]["occurrence"]: b["z_mm"] for b in setup["bands"]}
    assert sorted(bands) == [70, 75, 90, 94, 109]
    for i, node in enumerate(doc["nodes"][1:], 1):
        assert node["name"] == original.doc["nodes"][i]["name"]
        assert int(node["name"].rsplit(" ", 1)[1]) == i
        assert "scale" not in node
        primitive, = doc["meshes"][node["mesh"]]["primitives"]
        pbr = doc["materials"][primitive["material"]]["pbrMetallicRoughness"]
        assert "baseColorTexture" not in pbr
        p = fitted.rows(primitive["attributes"]["POSITION"], "VEC3")
        if i in bands:
            # Match the extruded portion at the tooth tips, before the
            # chamfer. The drawing frame has 50 millimetres per unit.
            points = [(50*(x*x+y*y)**0.5, 50*(z+node["translation"][2]))
                      for x, y, z in struct.iter_unpack("<3f", p)]
            radius = max(r for r, _ in points)
            tips = [z for r, z in points if radius-r < 0.05]
            assert max(abs(a-b) for a, b in zip(bands[i], (min(tips), max(tips)))) < 0.0001
        n = fitted.rows(primitive["attributes"]["NORMAL"], "VEC3")
        indices = fitted.rows(primitive["indices"], "SCALAR", 5125)
        assert len(p) == len(n)
        out += struct.pack("<I13fII", anchor(i), *node["translation"], *node["rotation"],
                           *pbr["baseColorFactor"], pbr["metallicFactor"], pbr["roughnessFactor"],
                           len(p)//12, len(indices)//4)
        for k in range(0, len(p), 12):
            out += p[k:k+12]
            out += n[k:k+12]
        out += indices
        for clip, length in [(assemble, 253), (separate, 74)]:
            pos, rot = clip[i, "translation"], clip[i, "rotation"]
            for k in range(length):
                out += pos[12*k:12*k+12]
                out += rot[16*k:16*k+16]
    return out


def encode(data):
    return base64.b64encode(gzip.compress(data, compresslevel=6, mtime=0)).decode("ascii")


def main():
    parser = argparse.ArgumentParser()
    for arg in ("wasm", "bindgen", "bindings", "original", "fitted", "setup", "out"):
        parser.add_argument("--"+arg, required=True, type=Path)
    parser.add_argument("--template", type=Path, default=Path(__file__).with_name("workbench.html"))
    args = parser.parse_args()
    args.bindings.mkdir(parents=True, exist_ok=True)
    with (args.bindings/"bindgen.log").open("wb") as log:
        subprocess.run([args.bindgen, "--target", "no-modules", "--out-dir", args.bindings, args.wasm],
                       check=True, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    setup = json.loads(args.setup.read_text(encoding="utf-8"))
    pack = geometry(Asset(args.original), Asset(args.fitted), setup)
    script = (args.bindings/"workbench.js").read_text(encoding="utf-8")
    # This edition of URX samples single-level shadow and depth textures
    # after per-pixel branches. WebGPU requires explicit LOD there. Limit
    # the adapter to this module and these labels, leaving the device and
    # all other shaders untouched.
    invoke = "arg0.createShaderModule(arg1)"
    assert script.count(invoke) == 1
    script = script.replace(invoke, "createUrxShader(arg0, arg1)")
    script += """
function createUrxShader(device, desc) {
    let code = desc.code;
    if (['urx3d.phong_instanced','urx3d.pbr_instanced','urx3d.textured_instanced'].includes(desc.label))
        code = code.replaceAll('textureSampleCompare(', 'textureSampleCompareLevel(');
    if (desc.label === 'urx3d.pbr_instanced')
        code = code.replace('textureSample(t_normal, s_normal, in.uv)',
                            'textureSampleLevel(t_normal, s_normal, in.uv, 0.0)');
    if (desc.label === 'urx3d.ssao') {
        // A filtering sampler is not a valid WebGPU depth binding.
        for (const uv of ['in.uv', 'in.uv + off'])
            code = code.replace('textureSample(t_depth, s_depth, ' + uv + ')',
                'textureLoad(t_depth, vec2i(clamp((' + uv + ') * dims, vec2f(0), dims - 1.0)), 0)');
    }
    return device.createShaderModule({...desc, code});
}
"""
    wasm = (args.bindings/"workbench_bg.wasm").read_bytes()
    html = args.template.read_text(encoding="utf-8")
    for tag, data in {"__BINDINGS__": script, "__SETUP__": json.dumps(setup, allow_nan=False),
                      "__GEOMETRY__": encode(pack), "__RUST__": encode(wasm)}.items():
        assert html.count(tag) == 1
        html = html.replace(tag, data)
    args.out.write_text(html, encoding="utf-8")
    print(f"{args.out.name}: {args.out.stat().st_size} bytes, 138 nodes, 253 + 74 keys, "
          f"{len(wasm)} WASM bytes, {len(pack)} geometry bytes")


if __name__ == "__main__":
    main()
