"""Bundle the gallery WASM module and its original fonts as a local page."""
import argparse
import base64
import gzip
import html
import re
from pathlib import Path


def data(blob):
    return base64.b64encode(blob).decode("ascii")


def pack(bindings, fonts, out):
    glue = (bindings / "garden.js").read_text(encoding="utf-8")
    wasm = (bindings / "garden_bg.wasm").read_bytes()
    if not wasm.startswith(b"\0asm") or "__wbg_init" not in glue or re.search(r"</script\b", glue, re.I):
        raise ValueError("Expected wasm-bindgen --target web --out-name garden")
    if out.suffix.lower() != ".html":
        raise ValueError("Expected .html output")
    faces = [("Inter", "Inter-400.ttf"), ("Source Serif 4", "SourceSerif4-Regular.ttf")]
    css = "\n".join(
        f'@font-face{{font-family:"{name}";src:url(data:font/ttf;base64,{data((fonts / filename).read_bytes())})}}'
        for name, filename in faces
    )
    license_text = ("Source Serif 4 © 2014 - 2023 Adobe (http://www.adobe.com/), with Reserved Font Name ‘Source’.\n"
                    + (fonts / "Inter-OFL.txt").read_text(encoding="utf-8"))
    body = """<!doctype html>
<html lang="ru"><head>
<meta charset="UTF-8"><meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Один сад, две грядки</title>
<style>
__FONTS__
html,body,canvas{margin:0;width:100%;height:100%;display:block;overflow:hidden;background:#e3e7df}
canvas{outline:none;touch-action:none;user-select:none}
#progress{position:fixed;inset:0;display:grid;place-items:center;pointer-events:none;color:#284636;font:16px Inter,sans-serif}
</style></head>
<body>
<canvas id="garden" tabindex="0" aria-label="Выберите месяц в таблице или на графике и измените число побегов кнопками плюс и минус"></canvas>
<div id="progress" role="status">Открываем полевой лист…</div>
<template id="font-licenses">__LICENSE__</template>
<script type="module">
__GLUE__
const progress = document.getElementById("progress");
try {
    const encoded = "__PAYLOAD__";
    const bytes = Uint8Array.fromBase64 ? Uint8Array.fromBase64(encoded)
        : Uint8Array.from(atob(encoded), c => c.charCodeAt(0));
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
    const [module] = await Promise.all([
        new Response(stream).arrayBuffer(),
        document.fonts.load('16px "Inter"', 'Лист'),
        document.fonts.load('16px "Source Serif 4"', 'Грядки'),
    ]);
    await __wbg_init({module_or_path: module});
    progress.remove();
    document.getElementById("garden").focus();
} catch (error) {
    progress.textContent = "Не удалось открыть лист. Нужен браузер с поддержкой WebAssembly и DecompressionStream.";
    console.error(error);
}
</script></body></html>"""
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(body.replace("__FONTS__", css).replace("__LICENSE__", html.escape(license_text))
                   .replace("__GLUE__", glue).replace("__PAYLOAD__", data(gzip.compress(wasm, compresslevel=6, mtime=0))),
                   encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bindings", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--fonts", type=Path, default=Path(__file__).resolve().parents[3] / "uzor-fonts/fonts")
    args = parser.parse_args()
    pack(args.bindings, args.fonts, args.out)
