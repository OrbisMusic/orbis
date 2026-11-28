#!/usr/bin/env python3
"""Prune stale Cargo build & incremental caches while keeping all active caches intact."""

import json
import os
import shutil
import subprocess
import sys
from collections import defaultdict


def dir_size(path: str) -> int:
    total = 0
    for root, _, files in os.walk(path):
        for name in files:
            try:
                total += os.path.getsize(os.path.join(root, name))
            except OSError:
                pass
    return total


def remove_path(path: str, dry_run: bool) -> int:
    sz = dir_size(path) if os.path.isdir(path) else (os.path.getsize(path) if os.path.exists(path) else 0)
    if not dry_run:
        shutil.rmtree(path, ignore_errors=True)
    return sz


def load_active_packages() -> set[str] | None:
    try:
        out = subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked"],
            stderr=subprocess.DEVNULL,
            text=True,
        )
        return {p["name"] for p in json.loads(out)["packages"]}
    except Exception:
        return None


def prune_profile_build(bdir: str, active_pkgs: set[str] | None, dry_run: bool) -> tuple[int, int]:
    if not os.path.isdir(bdir):
        return 0, 0
    reclaimed, removed = 0, 0
    for pkg in os.scandir(bdir):
        if not pkg.is_dir():
            continue
        subdirs = [e for e in os.scandir(pkg.path) if e.is_dir()]
        # Skip legacy `<pkg>-<hash>` build-script output dirs (no `fingerprint/` subdir)
        if not any(os.path.isdir(os.path.join(e.path, "fingerprint")) for e in subdirs):
            continue
        if active_pkgs is not None and pkg.name not in active_pkgs:
            reclaimed += remove_path(pkg.path, dry_run)
            removed += 1
            continue

        groups: dict[tuple, list[tuple[float, str]]] = defaultdict(list)
        for h in subdirs:
            fp_dir = os.path.join(h.path, "fingerprint")
            jfiles = sorted(f for f in os.listdir(fp_dir) if f.endswith(".json")) if os.path.isdir(fp_dir) else []
            if not jfiles:
                reclaimed += remove_path(h.path, dry_run)
                removed += 1
                continue
            # Keep run-build-script-* entries untouched (tiny metadata; host vs target share fields)
            if jfiles[0].startswith("run-build-script"):
                continue
            jpath = os.path.join(fp_dir, jfiles[0])
            try:
                with open(jpath) as f:
                    data = json.load(f)
                key = (
                    jfiles[0],
                    data.get("target"),
                    data.get("compile_kind"),
                    data.get("features"),
                    data.get("profile"),
                )
                groups[key].append((os.path.getmtime(jpath), h.path))
            except Exception:
                reclaimed += remove_path(h.path, dry_run)
                removed += 1

        for items in groups.values():
            if len(items) > 1:
                items.sort()
                for _, path in items[:-1]:
                    reclaimed += remove_path(path, dry_run)
                    removed += 1
    return reclaimed, removed


def prune_incremental(idir: str, dry_run: bool) -> tuple[int, int]:
    if not os.path.isdir(idir):
        return 0, 0
    groups: dict[str, list[tuple[float, str]]] = defaultdict(list)
    for entry in os.scandir(idir):
        if entry.is_dir():
            base = entry.name.rsplit("-", 1)[0]
            groups[base].append((entry.stat().st_mtime, entry.path))
    reclaimed, removed = 0, 0
    for items in groups.values():
        if len(items) > 1:
            items.sort()
            for _, path in items[:-1]:
                reclaimed += remove_path(path, dry_run)
                removed += 1
    return reclaimed, removed


def main() -> None:
    dry_run = "--dry-run" in sys.argv[1:]
    target_dir = next((a for a in sys.argv[1:] if not a.startswith("-")), "target")
    if not os.path.isdir(target_dir):
        print("No target/ directory to clean.")
        return

    active_pkgs = load_active_packages()
    total_bytes, total_dirs = 0, 0
    for profile in ("debug", "release"):
        b_sz, b_n = prune_profile_build(os.path.join(target_dir, profile, "build"), active_pkgs, dry_run)
        i_sz, i_n = prune_incremental(os.path.join(target_dir, profile, "incremental"), dry_run)
        total_bytes += b_sz + i_sz
        total_dirs += b_n + i_n

    for scratch in ("doc", "flycheck0", "tmp"):
        p = os.path.join(target_dir, scratch)
        if os.path.exists(p):
            total_bytes += remove_path(p, dry_run)
            total_dirs += 1

    action = "Would reclaim" if dry_run else "Reclaimed"
    print(f"{action} {total_bytes / 1e6:.1f} MB across {total_dirs} stale cache entries (active caches kept).")


if __name__ == "__main__":
    main()
