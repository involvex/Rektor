#!/usr/bin/env bash
# Bump the workspace package version across all Rektor crates.
# Usage: ./scripts/bump-version.sh 0.1.2
#        ./scripts/bump-version.sh 0.1.2 --dry-run
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 <version> [--dry-run]" >&2
  exit 2
fi

VERSION="${1#v}"
VERSION="${VERSION#V}"
DRY_RUN=0
if [[ "${2:-}" == "--dry-run" ]]; then
  DRY_RUN=1
fi

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "Version must look like 0.1.2 (got: $VERSION)" >&2
  exit 2
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT_TOML="$ROOT/Cargo.toml"

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT

python3 - "$ROOT_TOML" "$VERSION" "$DRY_RUN" <<'PY'
import pathlib, re, sys

root_toml = pathlib.Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"
root = root_toml.parent

text = root_toml.read_text(encoding="utf-8")
if "[workspace.package]" not in text:
    raise SystemExit(f"No [workspace.package] table in {root_toml}")

pkg = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text)
if not pkg:
    raise SystemExit("Could not parse [workspace.package]")

block = pkg.group(0)
if re.search(r'(?m)^version\s*=', block):
    new_block = re.sub(r'(?m)^version\s*=\s*"[^"]*"', f'version = "{version}"', block, count=1)
else:
    new_block = block.replace("[workspace.package]\n", f'[workspace.package]\nversion = "{version}"\n', 1)

root_next = text[: pkg.start()] + new_block + text[pkg.end() :]
print(f'root Cargo.toml -> version = "{version}"')

crate_updates = []
for path in sorted((root / "crates").rglob("Cargo.toml")):
    crate = path.read_text(encoding="utf-8")
    if re.search(r"(?m)^version\s*=\s*\{\s*workspace\s*=\s*true\s*\}", crate):
        crate_next = crate
    elif re.search(r'(?m)^version\s*=\s*"[^"]*"', crate):
        crate_next = re.sub(
            r'(?m)^version\s*=\s*"[^"]*"',
            "version = { workspace = true }",
            crate,
            count=1,
        )
    else:
        crate_next = re.sub(
            r"(?m)^(\[package\]\s*\n)",
            r"\1version = { workspace = true }\n",
            crate,
            count=1,
        )
    crate_updates.append((path, crate_next))
    rel = path.relative_to(root)
    print(f"{rel} -> version = {{ workspace = true }}")

if dry_run:
    print("Dry run only; no files written.")
    print(f"Tag when ready: git tag v{version} && git push origin v{version}")
    raise SystemExit(0)

root_toml.write_text(root_next, encoding="utf-8", newline="\n")
for path, crate_next in crate_updates:
    path.write_text(crate_next, encoding="utf-8", newline="\n")

print()
print(f"Bumped workspace to {version}.")
print(f"Commit, then: git tag v{version} && git push origin v{version}")
PY
