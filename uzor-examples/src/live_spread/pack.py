"""Bundle the gallery WASM module and its original fonts as a local page."""
import argparse
import base64
import gzip
import html
import re
from pathlib import Path


def data(blob):
    return base64.b64encode(blob).decode("ascii")


PAGES = {
    "calc": ("Счёт · Калькулятор", "Введите выражение и нажмите знак равенства. Нажмите на результат в ленте для продолжения.", "#132f31"),
    "line": ("Северный ход · Живая презентация", "Переключайте слайды стрелками влево и вправо. Выберите ячейку, измените данные и проверьте выручку.", "#102536"),
    "garden": ("Один сад, две грядки", "Выберите месяц в таблице или на графике и измените число побегов кнопками плюс и минус", "#e3e7df"),
    "poster": ("Эстамп · Белое море", "Выберите слой оттиска, сдвиньте его, скройте или измените палитру", "#17181d"),
    "budget": ("Тираж · Смета издания", "Выберите статью затрат, измените её вес или общий бюджет", "#f7f7f2"),
}


def pack(bindings, fonts, out, page="garden"):
    title, description, background = PAGES[page]
    glue = (bindings / "garden.js").read_text(encoding="utf-8")
    wasm = (bindings / "garden_bg.wasm").read_bytes()
    if not wasm.startswith(b"\0asm") or "__wbg_init" not in glue or re.search(r"</script\b", glue, re.I):
        raise ValueError("Expected wasm-bindgen --target web --out-name garden")
    if ("export function open_atelier(" in glue) != (page != "garden"):
        raise ValueError("Bindings do not match the requested page")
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
<title>__TITLE__</title>
<style>
__FONTS__
html,body,canvas{margin:0;width:100%;height:100%;display:block;overflow:hidden;background:__BG__}
canvas{outline:none;touch-action:none;user-select:none}
#progress{position:fixed;inset:0;display:grid;place-items:center;pointer-events:none;color:__INK__;font:16px Inter,sans-serif}
</style></head>
<body>
<canvas id="garden" tabindex="0" aria-label="__DESC__"></canvas>
<div id="progress" role="status">Открываем мастерскую…</div>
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
    __START__
    progress.remove();
    document.getElementById("garden").focus();
} catch (error) {
    progress.textContent = "Не удалось открыть лист. Нужен браузер с поддержкой WebAssembly и DecompressionStream.";
    console.error(error);
}
</script></body></html>"""
    launch = "" if page == "garden" else f'open_atelier("{page}");'
    body = (body.replace("__TITLE__", title).replace("__DESC__", description)
            .replace("__BG__", background).replace("__START__", launch)
            .replace("__INK__", "#ededed" if page in ("poster", "line", "calc") else "#284636"))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(body.replace("__FONTS__", css).replace("__LICENSE__", html.escape(license_text))
                   .replace("__GLUE__", glue).replace("__PAYLOAD__", data(gzip.compress(wasm, compresslevel=6, mtime=0))),
                   encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bindings", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--fonts", type=Path, default=Path(__file__).resolve().parents[3] / "uzor-fonts/fonts")
    parser.add_argument("--page", choices=PAGES, default="garden")
    args = parser.parse_args()
    pack(args.bindings, args.fonts, args.out, args.page)
