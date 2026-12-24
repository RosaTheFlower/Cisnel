# SPDX-License-Identifier: GPL-3.0-or-later
"""Refaz BIBLIOTECAS-RUST.txt e AVISOS.txt. Rode na raiz do projeto:
python licencas/gerar.py
O primeiro lista, a partir do Cargo.lock, o que entra no executável de Windows, com os
textos de licença que cada biblioteca publica no próprio pacote. O segundo junta a licença
do programa, os créditos e todos os textos, e aparece na janela Sobre.
"""
import json
import pathlib
import subprocess

TARGET = "x86_64-pc-windows-gnu"
meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET]
    )
)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = meta["resolve"]["root"]
used, stack = set(), [root]
while stack:
    current = stack.pop()
    if current not in used:
        used.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                stack.append(dep["pkg"])
used.discard(root)

rows, texts, bare = [], {}, []
for item in sorted((packages[i] for i in used), key=lambda p: (p["name"], p["version"])):
    label = f"{item['name']} {item['version']}"
    terms = item["license"] or "ver arquivo de licença"
    rows.append(f"{label} | {terms} | {item['repository'] or ''}")
    folder = pathlib.Path(item["manifest_path"]).parent
    files = [
        f
        for f in sorted([*folder.glob("*"), *folder.glob("fonts/*")])
        if f.is_file()
        and (
            f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT"))
            or (f.parent.name == "fonts" and f.suffix == ".txt")
        )
    ]
    # Com licença dupla, vale a MIT.
    mit = [f for f in files if "MIT" in f.name.upper()]
    if mit and " AND " not in terms:
        files = mit
    if not files:
        bare.append(label)
    for f in files:
        text = f.read_text("utf-8", "replace").strip()
        texts.setdefault(" ".join(text.split()), [text, []])[1].append(f"{label} ({f.name})")

out = [
    "Bibliotecas em Rust que entram no executável de Windows do RustCut.",
    "Arquivo gerado por licencas/gerar.py. Nome, versão, licença e endereço:",
    "",
    *rows,
    "",
    "Estas não trazem o texto da licença no pacote. Vale a licença indicada na lista:",
    ", ".join(bare),
]
for text, names in texts.values():
    out += ["", "=" * 78, "Vale para: " + ", ".join(names), "", text]
here = pathlib.Path(__file__).resolve().parent
path = here / "BIBLIOTECAS-RUST.txt"
path.write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(rows), "bibliotecas,", len(texts), "textos,", path.stat().st_size, "bytes")

notices = here / "AVISOS.txt"
loose = [f for f in sorted(here.glob("*.txt")) if f not in (path, notices)]
parts = [
    here.parent / "LICENSE",
    here.parent / "CREDITOS.md",
    *sorted(here.glob("*.md")),
    *loose,
    *sorted((here.parent / "dicionarios").glob("LICENCA-*.txt")),
    path,
]
names = [f.relative_to(here.parent).as_posix() for f in parts]
out = ["Avisos do RustCut. Arquivo gerado por licencas/gerar.py. Traz, nesta ordem:", "", *names]
for name, f in zip(names, parts):
    out += ["", "=" * 78, name, "=" * 78, "", f.read_text("utf-8").strip("\n")]
notices.write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(parts), "arquivos em AVISOS.txt,", notices.stat().st_size, "bytes")
