#!/usr/bin/env bash
# Generate SBOM.md (third-party dependency inventory) from
# Cargo.lock. Licenses are read from each crate's Cargo.toml in
# the local cargo registry when available; unknown = "见上游".
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${1:-SBOM.md}"
python3 - "$OUT" <<'PY'
import re, sys, glob, os
lock = open('Cargo.lock').read()
pkgs = re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"', lock)
pkgs = sorted(set(pkgs))
reg = {}
for toml in glob.glob(os.path.expanduser('~/.cargo/registry/src/*/ */Cargo.toml'.replace(' ',''))):
    pass
for toml in glob.glob(os.path.expanduser('~/.cargo/registry/src/*/*/Cargo.toml')):
    try:
        text = open(toml, encoding='utf-8', errors='ignore').read()
    except OSError:
        continue
    m = re.search(r'^name = "([^"]+)"', text, re.M)
    lic = re.search(r'^license = "([^"]+)"', text, re.M)
    if m and lic:
        reg.setdefault(m.group(1), lic.group(1))
version = re.search(r'^version = "([^"]+)"', open('Cargo.toml').read(), re.M).group(1)
lines = [f'# Novel Studio v{version} 第三方依赖清单（SBOM）', '',
         '由 scripts/sbom.sh 从 Cargo.lock 生成。Novel Studio 本体 MIT OR Apache-2.0；',
         'Lucide 图标 ISC（assets/icons/LICENSE-lucide.txt）；导出嵌入字体子集遵循原字体 OFL。', '',
         f'共 {len(pkgs)} 个包（含传递依赖）。', '',
         '| 包 | 版本 | 许可证 |', '|---|---|---|']
for name, ver in pkgs:
    lines.append(f'| {name} | {ver} | {reg.get(name, "见上游仓库")} |')
open(sys.argv[1], 'w').write('\n'.join(lines) + '\n')
print(f'{sys.argv[1]}: {len(pkgs)} packages')
PY
