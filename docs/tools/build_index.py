#!/usr/bin/env python3
"""Build docs/index.html from content.py and the pictures in docs/screens/."""
import html
import os
import re

from content import CLASSES, slug

DOCS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "https://github.com/dapperfu/TI-89"
TI_OS = "https://education.ti.com/en/software/details/en/6633925F6176419197BF6CA051F5F7B4/89ti89tioperatingsystem.html"

CSS = """
:root{--gold:#cfb991;--rush:#daaa00;--field:#ddb945;--dust:#ebd99f;--aged:#8e6f3e;--black:#000;--steel:#555960;--cool:#6f727b;--steam:#c4bfc0;--paper:#fff;--wash:#f7f4ec;--line:#e2dccd}
*{box-sizing:border-box}html{scroll-behavior:smooth;scroll-padding-top:72px}
body{margin:0;background:var(--paper);color:#1a1a1a;font:16px/1.6 "Source Sans 3","Source Sans Pro","Segoe UI",system-ui,sans-serif}
h1,h2,h3{font-family:"Franklin Gothic Medium","Libre Franklin","Arial Narrow",system-ui,sans-serif;line-height:1.15;text-wrap:balance}
a{color:var(--aged)}a:focus-visible,summary:focus-visible{outline:3px solid var(--rush);outline-offset:2px}
code,kbd{font:.92em/1.4 "JetBrains Mono",Consolas,Menlo,monospace}
kbd{border:1px solid var(--steam);border-bottom-width:2px;border-radius:4px;padding:0 .35em;background:#fff}
.top{position:sticky;top:0;z-index:5;background:var(--black);border-bottom:3px solid var(--gold);display:flex;flex-wrap:wrap;align-items:center;gap:4px 22px;padding:12px 28px}
.top b{color:#fff;margin-right:auto}.top a{color:var(--gold);text-decoration:none;font-weight:600}.top a:hover{color:#fff}
.hero{background:var(--black);color:#fff}
.hero>div{max-width:1180px;margin:auto;padding:56px 28px 0;display:grid;grid-template-columns:1fr 250px;gap:56px;overflow:hidden}
.hero h1{font-size:clamp(34px,5vw,54px);margin:0 0 18px}.hero p{color:#ddd;font-size:18px;max-width:58ch;margin:0 0 26px}
.hero img{width:250px;height:330px;object-fit:cover;object-position:top;display:block;align-self:end}
.go{display:inline-block;background:var(--gold);color:#000;font-weight:700;text-decoration:none;padding:12px 20px;border-radius:4px;margin:0 12px 40px 0}.go:hover{background:var(--field)}
.go.alt{background:none;color:var(--gold);box-shadow:inset 0 0 0 2px var(--gold)}
.page{max-width:1180px;margin:auto;padding:0 28px;display:grid;grid-template-columns:200px minmax(0,1fr);gap:56px}
.toc{position:sticky;top:64px;align-self:start;max-height:calc(100vh - 64px);overflow:auto;padding:44px 0;font-size:15px}
.toc details{border-bottom:1px solid var(--line);padding:7px 0}.toc summary{cursor:pointer;font-weight:700}
.toc a{display:block;text-decoration:none;color:var(--steel);padding:2px 0 2px 14px}.toc a:hover{color:#000}.toc details>a:first-of-type{color:var(--aged);font-weight:600}
main>section{padding:44px 0 28px;border-bottom:1px solid var(--line)}main>section:last-child{border:0}
h2{font-size:34px;margin:0}.sub{color:var(--aged);font-size:19px;font-weight:600;margin:4px 0 14px}.lead{max-width:70ch;color:#333}
article{padding:26px 0;border-top:1px solid var(--line);margin-top:26px}
article h3{font:700 20px/1.3 "JetBrains Mono",Consolas,Menlo,monospace;margin:0 0 6px;overflow-wrap:anywhere}
article p{margin:0 0 12px;max-width:70ch}
.ex{display:flex;gap:12px;background:var(--wash);padding:10px 14px;border-radius:4px;margin:0 0 16px;align-items:baseline}
.ex span{color:var(--aged);font-weight:700;font-size:14px}.ex code{overflow-wrap:anywhere;min-width:0}
.note{background:#fdf6dd;padding:10px 14px;border-radius:4px;font-size:15px}
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,290px),1fr));gap:20px}
figure{margin:0}figure a{display:block;border-radius:5px;overflow:hidden;box-shadow:0 0 0 1px var(--steam)}figure a:hover{box-shadow:0 0 0 3px var(--gold)}
figure img{display:block;width:100%;height:auto}figcaption{font-size:14.5px;color:var(--steel);padding-top:7px;line-height:1.4}figcaption b{color:#000}
.start{display:grid;gap:10px;max-width:70ch;padding-left:22px}
footer{background:var(--black);color:#bbb;margin-top:40px}footer div{max-width:1180px;margin:auto;padding:28px;font-size:15px}footer a{color:var(--gold)}
dialog{border:0;padding:0;background:none;max-width:96vw;max-height:96vh}dialog::backdrop{background:rgba(0,0,0,.88)}
dialog img{display:block;max-width:96vw;max-height:90vh;border-radius:6px}dialog p{color:#fff;text-align:center;margin:10px 0 0}
@media(max-width:860px){.page{grid-template-columns:minmax(0,1fr);gap:0}.toc{display:none}.hero>div{grid-template-columns:1fr;padding-top:40px}.hero img{display:none}.top{padding:12px 20px}.page{padding:0 20px}}
@media(prefers-reduced-motion:reduce){html{scroll-behavior:auto}}
"""

JS = """
const box=document.querySelector('dialog'),pic=box.querySelector('img'),text=box.querySelector('p');
document.querySelector('main').addEventListener('click',e=>{const a=e.target.closest('figure a');
if(!a||e.ctrlKey||e.metaKey||e.shiftKey)return;e.preventDefault();pic.src=a.href;pic.alt=a.firstElementChild.alt;
text.textContent=a.parentElement.querySelector('figcaption').textContent;box.showModal()});
box.addEventListener('click',()=>box.close());
"""


def plain(text):
    return html.escape(html.unescape(re.sub(r"<[^>]+>", "", text)), quote=True)


def figure(folder, step):
    name, caption = step[1:].split("|", 1)
    path = f"screens/{folder}/{name}.png"
    if not os.path.exists(os.path.join(DOCS, path)):
        raise SystemExit(f"missing picture: {path}")
    return (f'<figure><a href="{path}"><img src="{path}" width="1280" height="800" loading="lazy" '
            f'alt="Calculator screen: {plain(caption)}"></a><figcaption>{caption}</figcaption></figure>')


def article(c, f):
    s = slug(f["call"])
    shots = "".join(figure(f"{c['id']}/{s}", x) for x in f["steps"] if x[0] == ">")
    note = f'<p class="note">{f["note"]}</p>' if f["note"] else ""
    example = html.escape(f["example"].replace("¯", "−"))
    return (f'<article id="{c["id"]}-{s}"><h3>{html.escape(f["call"])}</h3><p>{f["what"]}</p>'
            f'<div class="ex"><span>Example</span><code>{example}</code></div>{note}<div class="shots">{shots}</div></article>')


def section(c):
    body = "".join(article(c, f) for f in c["functions"])
    if "extra" in c:
        anchor, title, text, code = c["extra"]
        body += (f'<article id="{anchor}"><h3>{html.escape(title)}</h3><p>{text}</p>'
                 f'<div class="ex"><code>{html.escape(code.replace("¯", "−"))}</code></div></article>')
    if "footnote" in c:
        body += f'<p class="note">{c["footnote"]}</p>'
    return (f'<section id="{c["id"]}"><h2>{c["code"]}</h2><p class="sub">{html.escape(c["name"])}</p>'
            f'<p class="lead">{c["lead"]}</p>{body}</section>')


def toc(c):
    links = "".join(f'<a href="#{c["id"]}-{slug(f["call"])}">{html.escape(f["call"].split("(")[0])}</a>' for f in c["functions"])
    return f'<details><summary>{c["code"]}</summary><a href="#{c["id"]}">Overview</a>{links}</details>'


def main():
    page = f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>TI-89 programs for Purdue engineering courses</title>
<meta name="description" content="TI-BASIC programs for ME 365, ME 452, ME 572, ME 575, and STAT 514, with examples and screenshots.">
<style>{CSS}</style></head><body>
<nav class="top"><b>TI-89 programs</b><a href="#start">Get started</a><a href="emu.html">Emulator</a><a href="{REPO}">GitHub</a></nav>
<header class="hero"><div><div><h1>TI-89 programs for Purdue engineering courses</h1>
<p>TI-BASIC study programs for measurement, machine design, robotics, control, and experimental design. Every function is listed here with a worked example and the screen it produces.</p>
<a class="go" href="emu.html">Run them in your browser</a><a class="go alt" href="#me365">Browse the functions</a></div>
<img src="screens/hero.webp" width="880" height="1968" alt="A TI-89 Titanium showing rotz(θ) and its rotation matrix"></div></header>
<div class="page"><aside class="toc" aria-label="Functions">{"".join(toc(c) for c in CLASSES)}</aside><main>
<section id="start"><h2>Get started</h2><p class="sub">In the browser, or on a calculator</p>
<ol class="start"><li>Open the <a href="emu.html">emulator</a>. It runs in the page and keeps its memory in your browser.</li>
<li>Download the <a href="{TI_OS}">TI-89 Titanium operating system</a> from TI and drop the <code>.89u</code> file on the calculator. The programs need TI's OS, which cannot be included here.</li>
<li>All of the programs then load by themselves. Type, for example, <code>me572\\rotz(θ)</code>.</li></ol>
<p>For a real TI-89, send the <code>.89p</code>, <code>.89f</code>, and <code>.89e</code> files from the <a href="{REPO}">repository</a> with TI Connect or TiLP.</p></section>
{"".join(section(c) for c in CLASSES)}
</main></div>
<footer><div><p>Programs: BSD 3-Clause, <a href="{REPO}">source on GitHub</a>. Emulator: GPL-2.0-or-later, <a href="{REPO}/tree/master/emulator">source</a>, based on <a href="http://lpg.ticalc.org/prj_tiemu/">TiEmu</a> (<a href="https://github.com/debrouxl/tiemu">code</a>).</p>
<p>Screenshots come from the emulator running TI's OS 3.10. Not affiliated with or endorsed by Purdue University or Texas Instruments.</p></div></footer>
<dialog aria-label="Screenshot"><img src="data:," alt=""><p></p></dialog><script>{JS}</script></body></html>
"""
    with open(os.path.join(DOCS, "index.html"), "w", encoding="utf-8") as out:
        out.write(page)


if __name__ == "__main__":
    main()
