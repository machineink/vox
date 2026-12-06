"""Builds vox-technical-design.pdf from content/*.html, the diagram modules and img/.

    python3 docs/technical-design/build.py            # writes docs/technical-design/vox-technical-design.pdf
    python3 docs/technical-design/build.py --html     # also keeps the assembled HTML in build/

The content is plain HTML fragments with a few markers the build expands:

    <figure data-fig="gen.system">caption</figure>      a diagram from fig_gen / fig_render / fig_portal
    <figure data-img="img/height.png" data-w="70%">caption</figure>   a picture (path from this folder
                                                         or the repository root)
    {{fig:gen.system}}                                   "Figure 7", linked
    {{sec:some-id}}                                      "§12", linked (an h2 or h3 id)
    <h1 id=..>, <h2 id=..>, <h3 id=..>                   parts, chapters and sections; numbered here

Chrome (headless) prints the PDF twice: the first print finds the page each chapter starts on, the
second writes those page numbers into the contents.
"""

import html
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE))

import fig_gen  # noqa: E402
import fig_portal  # noqa: E402
import fig_render  # noqa: E402

FIGS = {"gen": fig_gen.FIGS, "ren": fig_render.FIGS, "por": fig_portal.FIGS}
OUT = HERE / "vox-technical-design.pdf"
CHROME = shutil.which("google-chrome-stable") or shutil.which("google-chrome") or shutil.which("chromium")


def resolve_img(src):
    for base in (HERE, ROOT):
        p = base / src
        if p.exists():
            return p.as_uri()
    raise SystemExit(f"missing picture: {src}")


def assemble():
    parts = sorted((HERE / "content").glob("*.html"))
    body = "\n".join(p.read_text() for p in parts)

    # -- headings: number chapters (h2) and sections (h3) --------------------------------------
    heads = []  # (level, id, number, title text)
    chap = 0
    sec = 0
    appendix = False

    def number_heading(m):
        nonlocal chap, sec, appendix
        tag, attrs, inner = m.group(1), m.group(2), m.group(3)
        idm = re.search(r'id="([^"]+)"', attrs)
        hid = idm.group(1) if idm else f"h-{len(heads)}"
        if not idm:
            attrs += f' id="{hid}"'
        text = re.sub(r"<[^>]+>", "", re.sub(r'<span class="kicker">(.*?)</span>', r"\1 · ", inner))
        nonum = "nonum" in attrs
        if tag == "h1":
            if 'class="title' in attrs:
                return m.group(0)
            if "appendix" in attrs:
                appendix = True
            heads.append((1, hid, "", text))
            return f"<h1{attrs}>{inner}<span class=mk>@@{hid}@@</span></h1>"
        if tag == "h2":
            if nonum:
                heads.append((2, hid, "", text))
                return f"<h2{attrs}>{inner}<span class=mk>@@{hid}@@</span></h2>"
            chap += 1
            sec = 0
            num = chr(ord("A") + chap - 1 - appendix_start[0]) if appendix else str(chap)
            heads.append((2, hid, num, text))
            return (f'<h2{attrs}><span class=num>{num}</span>{inner}'
                    f"<span class=mk>@@{hid}@@</span></h2>")
        # h3
        if nonum:
            heads.append((3, hid, "", text))
            return f"<h3{attrs}>{inner}</h3>"
        sec += 1
        cnum = chr(ord("A") + chap - 1 - appendix_start[0]) if appendix else str(chap)
        num = f"{cnum}.{sec}"
        heads.append((3, hid, num, text))
        return f"<h3{attrs}><span class=num>{num}</span>{inner}</h3>"

    # The appendix's chapters are lettered from A: remember the chapter count where it starts.
    appendix_start = [0]
    out = []
    pos = 0
    for m in re.finditer(r"<(h[123])([^>]*)>(.*?)</\1>", body, flags=re.S):
        out.append(body[pos:m.start()])
        if m.group(1) == "h1" and "appendix" in m.group(2):
            appendix_start[0] = chap
        out.append(number_heading(m))
        pos = m.end()
    out.append(body[pos:])
    body = "".join(out)

    # -- figures ----------------------------------------------------------------------------------
    fig_no = {}
    count = 0

    def figure(m):
        nonlocal count
        attrs, cap = m.group(1), m.group(2).strip()
        count += 1
        fm = re.search(r'data-fig="([a-z]+)\.([a-z0-9_]+)"', attrs)
        im = re.search(r'data-img="([^"]+)"', attrs)
        wm = re.search(r'data-w="([^"]+)"', attrs)
        cls = re.search(r'class="([^"]+)"', attrs)
        cls = f" {cls.group(1)}" if cls else ""
        if fm:
            key = f"{fm.group(1)}.{fm.group(2)}"
            fid = f"fig-{fm.group(1)}-{fm.group(2)}"
            inner = FIGS[fm.group(1)][fm.group(2)]()
        elif im:
            key = im.group(1)
            fid = "fig-" + re.sub(r"[^a-z0-9]+", "-", im.group(1).lower()).strip("-")
            w = wm.group(1) if wm else "100%"
            inner = f'<img src="{resolve_img(im.group(1))}" style="width:{w}" alt="">'
        else:
            raise SystemExit(f"figure without data-fig or data-img: {attrs}")
        fig_no[key] = (count, fid)
        return (f'<figure class="fig{cls}" id="{fid}">{inner}'
                f"<figcaption><b>Figure {count}.</b> {cap}</figcaption></figure>")

    body = re.sub(r"<figure([^>]*)>(.*?)</figure>", figure, body, flags=re.S)

    def ref(m):
        kind, key = m.group(1), m.group(2)
        if kind == "fig":
            if key not in fig_no:
                raise SystemExit(f"unknown figure reference: {key}")
            n, fid = fig_no[key]
            return f'<a class=xref href="#{fid}">Figure {n}</a>'
        for lvl, hid, num, text in heads:
            if hid == key:
                return f'<a class=xref href="#{hid}">§{num}</a>'
        raise SystemExit(f"unknown section reference: {key}")

    body = re.sub(r"\{\{(fig|sec):([^}]+)\}\}", ref, body)
    body = re.sub(r'src="repo:([^"]+)"', lambda m: f'src="{resolve_img(m.group(1))}"', body)
    return body, heads


def toc_html(heads, pages):
    rows = []
    for lvl, hid, num, text in heads:
        if lvl == 3 or hid in ("contents", "cover"):
            continue
        pg = pages.get(hid, "000")
        cls = "toc1" if lvl == 1 else "toc2"
        n = f"<span class=tn>{num}</span>" if num else "<span class=tn></span>"
        rows.append(f'<div class="{cls}"><a href="#{hid}">{n}<span class=tt>{html.escape(text)}</span>'
                    f"<span class=tp>{pg}</span></a></div>")
    return "\n".join(rows)


def page_html(body, toc, markers):
    css = (HERE / "style.css").read_text()
    if not markers:
        body = re.sub(r"<span class=mk>@@[^@]+@@</span>", "", body)
    return (f"<!doctype html><html lang=en><head><meta charset=utf-8>"
            f"<title>Vox: procedural generation, rendering and portals</title>"
            f"<style>{css}</style></head><body>" + body.replace("<!--toc-->", toc) + "</body></html>")


def print_pdf(html_path, pdf_path):
    if not CHROME:
        raise SystemExit("needs google-chrome-stable (or chromium) on the PATH")
    with tempfile.TemporaryDirectory() as prof:
        subprocess.run([CHROME, "--headless=new", "--no-sandbox", "--disable-gpu", f"--user-data-dir={prof}",
                        "--no-pdf-header-footer", "--generate-pdf-document-outline",
                        f"--print-to-pdf={pdf_path}", html_path.as_uri()],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def find_pages(pdf_path):
    text = subprocess.run(["pdftotext", "-raw", str(pdf_path), "-"], check=True, capture_output=True,
                          text=True).stdout
    pages = {}
    for i, page in enumerate(text.split("\f"), start=1):
        for hid in re.findall(r"@@([^@\s]+)@@", page):
            pages.setdefault(hid, i)
    return pages


def main():
    keep_html = "--html" in sys.argv
    body, heads = assemble()
    work = Path(tempfile.mkdtemp(prefix="vox-td-"))
    try:
        h1 = work / "pass1.html"
        p1 = work / "pass1.pdf"
        h1.write_text(page_html(body, toc_html(heads, {}), markers=True))
        print_pdf(h1, p1)
        pages = find_pages(p1)
        missing = [hid for lvl, hid, _, _ in heads if lvl < 3 and hid not in pages]
        if missing:
            print("warning: no page found for", ", ".join(missing), file=sys.stderr)
        h2 = work / "pass2.html"
        h2.write_text(page_html(body, toc_html(heads, pages), markers=False))
        print_pdf(h2, OUT)
        n = subprocess.run(["pdfinfo", str(OUT)], capture_output=True, text=True).stdout
        npages = re.search(r"Pages:\s+(\d+)", n)
        print(f"wrote {OUT.relative_to(ROOT)} ({npages.group(1) if npages else '?'} pages, "
              f"{OUT.stat().st_size / 1e6:.1f} MB)")
        if keep_html:
            (HERE / "build").mkdir(exist_ok=True)
            shutil.copy(h2, HERE / "build" / "vox-technical-design.html")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
