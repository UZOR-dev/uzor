"""List reusable elements, validate a recipe or pack prebuilt wasm-bindgen output."""
from pathlib import Path
import argparse
import sys
import json
import re
import subprocess
import tomllib

HERE = Path(__file__).resolve().parent


def read(path):
    return path.read_text(encoding="utf-8")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def validate(root, catalog):
    require(catalog["schema_version"] == 1, "unsupported catalog version")
    items, apps = catalog["components"], catalog["apps"]
    for rows in (items, apps):
        ids = [row["id"] for row in rows]
        require(len(set(ids)) == len(ids) and all(re.fullmatch(r"[a-z][a-z0-9-]+", k) for k in ids),
                "bad or repeated id")
    keys = {item["id"] for item in items}
    for item in items:
        crate = item["crate"]
        require(re.fullmatch(r"uzor(-[a-z]+)*", crate), "invalid crate")
        base = root / crate
        manifest = tomllib.loads(read(base / "Cargo.toml"))
        require(manifest["package"]["name"] == crate, f"{crate} package mismatch")
        require(set(item["features"]) <= manifest.get("features", {}).keys(), f"{crate} feature mismatch")
        source = (root / item["source"]).resolve()
        require(source.is_relative_to((base / "src").resolve()), "source outside crate")
        symbol = item["symbol"]
        require(symbol.startswith(crate.replace("-", "_") + "::"), "unexpected source namespace")
        ident = re.escape(symbol.split("::")[-1])
        require(re.search(rf"^pub (?:struct|fn|trait|enum|type) {ident}\b", read(source), re.M), symbol)
    examples = root / "uzor-examples"
    manifest = tomllib.loads(read(examples / "Cargo.toml"))
    launcher = read(examples / "src/catalog.rs")
    hosts = read(examples / "src/atelier/web.rs")
    packer = read(examples / "src/live_spread/pack.py")
    for app in apps:
        name = app["id"]
        require(set(app["uses"]) <= keys, f"unknown component for {name}")
        src = (root / app["source"]).resolve()
        require(src.is_relative_to((examples / "src").resolve()) and src.is_file(), f"{name} source")
        for group, field in (("bin", "bin"), ("example", "wasm")):
            require(app[field] in {row["name"] for row in manifest[group]}, f"missing {field}")
        require(app["source"] in launcher and f'"{name}": (' in packer, f"{name} missing in host")
        if app["bin"] == "atelier":
            require(app["args"] == [name] and f'"{name}"' in hosts, f"{name} argument")
        require(f'id="{name}"' in read(HERE / "index.html"), f"{name} tab missing")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=HERE.parent)
    parser.add_argument("--app", help="limit to one application")
    parser.add_argument("--part", help="look up a reusable part by ID")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--pack", type=Path, metavar="OUTPUT")
    parser.add_argument("--atelier", type=Path, help="atelier_web bindings")
    parser.add_argument("--garden", type=Path, help="live_spread_web bindings")
    args = parser.parse_args()
    root = args.root.resolve()
    catalog = json.loads(read(HERE / "catalog.json"))
    try:
        validate(root, catalog)
    except (OSError, KeyError, TypeError, ValueError) as err:
        parser.error(str(err))
    parts, apps = catalog["components"], catalog["apps"]
    if args.app:
        apps = [a for a in apps if a["id"] == args.app]
        if not apps:
            parser.error("unknown app")
        parts = [p for p in parts if p["id"] in apps[0]["uses"]]
    if args.part:
        parts = [p for p in parts if p["id"] == args.part]
        if not parts:
            parser.error("unknown part in this selection")
        apps = [a for a in apps if args.part in a["uses"]]
    if args.pack:
        if args.part:
            parser.error("choose --app or omit it to pack all examples")
        jobs = [(a, args.garden if a["id"] == "garden" else args.atelier) for a in apps]
        if any(not bindings for _, bindings in jobs):
            parser.error("provide the corresponding --atelier or --garden bindings")
        for a, bindings in jobs:
            name = a["id"]
            subprocess.run([sys.executable, root / "uzor-examples/src/live_spread/pack.py",
                            bindings, args.pack / f"{name}.html", "--page", name], check=True)
        if not args.app:
            (args.pack / "index.html").write_bytes((HERE / "index.html").read_bytes())
    if args.json:
        print(json.dumps({**catalog, "components": parts, "apps": apps}, indent=2))
    else:
        for p in parts:
            print(f"{p['id']:16} {p['symbol']}")
        for a in apps:
            print(f"{a['id']:16} {a['bin']} {' '.join(a['args'])}  |  {a['wasm']}")


if __name__ == "__main__":
    main()
