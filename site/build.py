#!/usr/bin/env python3
import html
import json
import re
import shutil
import sys
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parent
REPO = SITE.parent
URL = "https://meserico.github.io/bytepad/"
SOURCE = "https://github.com/meserico/bytepad"
LANGS = ["en", "it", "de", "es", "fr"]
THEME_COLORS = ("editor", "surface", "raised", "border", "text", "muted", "accent")
DEFAULT_THEME = "midnight"
SYSTEMS = ("linux", "windows", "macos")
LABELS = {
    ("linux", "x86_64"): "AppImage x86_64", ("linux", "aarch64"): "AppImage ARM",
    ("windows", "x86_64"): "Windows x64",
    ("macos", "arm64"): "Apple silicon", ("macos", "x86_64"): "Intel",
}


def path(lang):
    return "" if lang == "en" else f"{lang}/"


def themes():
    source = (REPO / "crates/bytepad/src/ui/theme.rs").read_text("utf-8")
    for seed in re.findall(r"Seed \{\s+(id:.*?)\n    \}", source, re.S):
        name = re.search(r'name: "([^"]+)"', seed)[1]
        colors = {key: "#" + re.search(rf"{key}: 0x(\w{{6}})", seed)[1] for key in THEME_COLORS}
        yield re.search(r'id: "([^"]+)"', seed)[1], name, colors


def style(colors):
    return ";".join(f"--{color}:{value}" for color, value in colors.items())


def theme_buttons(root):
    out = ""
    for key, name, colors in themes():
        checked = " checked" if key == DEFAULT_THEME else ""
        out += (f'<label style="{style(colors)}"><input type="radio" name="theme" id="theme-{key}" value="{key}"{checked} '
                f'data-image="{root}img/shots/{key}"><span class="swatch" aria-hidden="true"></span>{name}</label>')
    return out


def shot(name, root, alt, sizes, eager=False):
    loading = 'fetchpriority="high"' if eager else 'loading="lazy"'
    return (f'<img src="{root}img/shots/{name}-1200.webp" srcset="{root}img/shots/{name}-1200.webp 1200w, '
            f'{root}img/shots/{name}-2400.webp 2400w" sizes="{sizes}" '
            f'width="1200" height="750" alt="{alt}" {loading} decoding="async">')


def syntaxes():
    files = (REPO / "crates/bytepad-syntax/languages").glob("[!_]*.toml")
    return sorted((tomllib.loads(file.read_text("utf-8"))["name"] for file in files), key=str.casefold)


def plugins(lang):
    texts = {}
    for line in (REPO / f"plugins/locales/{lang}.lang").read_text("utf-8").splitlines():
        key, _, value = line.partition(" = ")
        texts[key] = value
    names = [file.parent.name for file in (REPO / "plugins").glob("*/plugin.toml")]
    return sorted(((texts[f"{name}.name"], texts[f"{name}.description"]) for name in names), key=lambda p: p[0].casefold())


def locales():
    source = (REPO / "crates/bytepad-i18n/src/lib.rs").read_text("utf-8")
    known = {file.stem for file in (REPO / "crates/bytepad-i18n/locales").glob("*.lang")}
    found = [(code, name) for code, name in re.findall(r'^\s+"([\w-]+)" "([^"]+)"', source, re.M) if code in known]
    if len(found) != len(known):
        raise SystemExit(f"found {len(found)} of {len(known)} interface languages")
    return found


def packages():
    source = (REPO / "pad-cmd.py").read_text("utf-8")
    listed = re.search(r"RELEASE_PACKAGES = (.*)", source)[1]
    version = tomllib.loads((REPO / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
    names = {
        "linux": f"BytePad-{version}-{{}}.AppImage",
        "windows": f"BytePad-{version}-windows-{{}}-setup.exe",
        "macos": f"BytePad-{version}-macos-{{}}.dmg",
    }
    for system, architecture in re.findall(r'\("(\w+)", "(\w+)"\)', listed):
        yield system, architecture, f"{SOURCE}/releases/download/v{version}/{names[system].format(architecture)}"


def downloads(text):
    out = ""
    files = list(packages())
    for system in SYSTEMS:
        links = "".join(f'<a class="button" href="{url}">{LABELS[system, architecture]}</a>'
                        for owner, architecture, url in files if owner == system)
        out += f'<li><h3>{text[system]}</h3><p>{text[system + "_text"]}</p><div class="files">{links}</div></li>'
    return out


def build(out):
    texts = {lang: json.loads((SITE / f"i18n/{lang}.json").read_text("utf-8")) for lang in LANGS}
    for lang, text in texts.items():
        if text.keys() != texts["en"].keys():
            raise SystemExit(f"i18n/{lang}.json: different keys {sorted(text.keys() ^ texts['en'].keys())}")
    if out.exists():
        shutil.rmtree(out)
    for folder in ("css", "fonts", "img", "js"):
        shutil.copytree(SITE / folder, out / folder)
    shutil.copy(REPO / "packaging/linux/com.meserico.bytepad.svg", out / "img/logo.svg")
    template = (SITE / "template.html").read_text("utf-8")
    codes = [*zip(LANGS, LANGS), ("x-default", "en")]
    names = syntaxes()
    interface = locales()
    wide = "(max-width: 640px) 160vw, (max-width: 1340px) 92vw, 1240px"
    half = "(max-width: 640px) 92vw, 600px"
    theme_colors = next(colors for key, _, colors in themes() if key == DEFAULT_THEME)
    for lang, raw in texts.items():
        included = plugins(lang)
        counts = {"syntaxes": len(names), "plugins": len(included), "locales": len(interface)}
        text = {key: re.sub(r"\{(\w+)\}", lambda m: str(counts[m[1]]), html.escape(value)) for key, value in raw.items()}
        root = "../" if path(lang) else ""
        values = text | {
            "lang": lang, "root": root, "base": URL, "url": URL + path(lang), "source": SOURCE,
            "count_syntaxes": str(len(names)),
            "hreflang": "\n".join(f'<link rel="alternate" hreflang="{code}" href="{URL}{path(l)}">' for code, l in codes),
            "lang_links": "".join(
                f'<li><a href="{root or "./"}{path(l)}" hreflang="{l}" lang="{l}"{" aria-current=page" if l == lang else ""}>'
                f'{texts[l]["lang_name"]}</a></li>' for l in LANGS),
            "theme_buttons": theme_buttons(root), "theme_style": style(theme_colors),
            "shot_hero": shot("graphite", root, text["alt_hero"], wide, eager=True),
            "shot_theme": shot(DEFAULT_THEME, root, text["alt_theme"], wide),
            "shot_json": shot("json", root, text["alt_json"], half),
            "shot_compare": shot("compare", root, text["alt_compare"], half),
            "syntax_list": " ".join(f"<li>{html.escape(name)}</li>" for name in names),
            "plugin_list": "".join(f"<div><dt>{html.escape(n)}</dt><dd>{html.escape(d)}</dd></div>" for n, d in included),
            "locale_list": " ".join(f'<li lang="{code}" dir="auto">{html.escape(name)}</li>' for code, name in interface),
            "downloads": downloads(text),
        }
        page = re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], template)
        target = out / path(lang)
        target.mkdir(exist_ok=True)
        (target / "index.html").write_text(page, "utf-8")
    print(f"{len(LANGS)} pages in {out}")


if __name__ == "__main__":
    build(Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else SITE / "_site")
