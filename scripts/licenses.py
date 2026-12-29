#!/usr/bin/env python3
"""Sinh THIRD_PARTY_NOTICES.md và sbom/gearo-for-work.cdx.json từ Cargo.lock.

    python3 scripts/licenses.py           ghi lại hai file
    python3 scripts/licenses.py --check   báo lỗi nếu file trong repo đã cũ (dùng trong CI)
"""
import json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["aarch64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
ASSETS = [
    ("Be Vietnam Pro", "OFL-1.1", "https://github.com/bettergui/BeVietnamPro", "Phông chữ, nhúng trong ứng dụng"),
    ("Lucide", "ISC", "https://lucide.dev", "Biểu tượng, nhúng trong ứng dụng qua gpui-kit-assets"),
]


def packages():
    found = {}
    for target in TARGETS:  # gọi riêng từng nền tảng: cargo 1.100 sập khi lọc nhiều nền tảng cùng lúc
        cmd = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
        meta = json.loads(subprocess.check_output(cmd, cwd=ROOT))
        pkgs = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        todo = [i for i, p in pkgs.items() if p["name"] in ("gfw-desktop", "gfw-host")]
        seen = set()
        while todo:  # chỉ phụ thuộc đi vào bản phát hành, bỏ phụ thuộc chỉ dùng khi test
            i = todo.pop()
            if i in seen:
                continue
            seen.add(i)
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] != "dev" for k in d["dep_kinds"])]
        found.update((i, pkgs[i]) for i in seen if not pkgs[i]["name"].startswith("gfw-"))
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def notices(pkgs, catalog):
    out = ["# Thành phần của bên thứ ba", "", "File này do `scripts/licenses.py` sinh ra, đừng sửa tay.", "",
           "## Tài nguyên nhúng", "", "| Tên | Giấy phép | Nguồn | Ghi chú |", "|---|---|---|---|"]
    out += [f"| {n} | {l} | {u} | {d} |" for n, l, u, d in ASSETS]
    out += ["", "## Tải về khi người dùng đồng ý, không kèm trong bộ cài", "", "| Tên | Giấy phép | Nguồn | SHA-256 |", "|---|---|---|---|"]
    out += [f"| llama.cpp {e['version']} {e['os']}-{e['arch']} {e['backend']} | {e['license']} | {f['url']} | `{f['sha256']}` |" for e in catalog["engines"] for f in e["files"]]
    out += [f"| {m['name']} {m['quantization']} | {m['license']} | {m['url']} | `{m['sha256']}` |" for m in catalog["models"]]
    out += ["", "## Mã sửa đổi", "",
            "`vendor/zed-xim-ctext`: mã của `xim-ctext` 0.5.1 (MIT, https://github.com/Riey/xim-rs), đổi tên để thay bản 0.3.0 có lỗi. Xem docs/adr/0003.",
            "", f"## Thư viện Rust ({len(pkgs)})", "", "| Tên | Phiên bản | Giấy phép | Nguồn |", "|---|---|---|---|"]
    out += [f"| {p['name']} | {p['version']} | {p['license'] or 'xem file ' + str(p['license_file'])} | {p['repository'] or ''} |" for p in pkgs]
    return "\n".join(out) + "\n"


def sbom(pkgs, version):
    return json.dumps({
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"type": "application", "name": "gearo-for-work", "version": version, "licenses": [{"license": {"id": "MIT"}}]}},
        "components": [{
            "type": "library", "name": p["name"], "version": p["version"],
            "purl": f"pkg:cargo/{p['name']}@{p['version']}",
            **({"licenses": [{"expression": p["license"].replace("/", " OR ")}]} if p["license"] else {}),
        } for p in pkgs],
    }, ensure_ascii=False, indent=1) + "\n"


def main():
    pkgs = packages()
    catalog = json.loads((ROOT / "crates/models/catalog.json").read_text())
    version = next(l.split('"')[1] for l in (ROOT / "Cargo.toml").read_text().splitlines() if l.startswith("version"))
    files = {ROOT / "THIRD_PARTY_NOTICES.md": notices(pkgs, catalog), ROOT / "sbom/gearo-for-work.cdx.json": sbom(pkgs, version)}
    if "--check" in sys.argv:
        old = [str(f.relative_to(ROOT)) for f, text in files.items() if not f.exists() or f.read_text() != text]
        sys.exit(f"Đã cũ, chạy lại scripts/licenses.py: {', '.join(old)}" if old else 0)
    for f, text in files.items():
        f.parent.mkdir(exist_ok=True)
        f.write_text(text)
    print(len(pkgs), "thư viện;", "thiếu giấy phép:", [p["name"] for p in pkgs if not p["license"]])


main()
