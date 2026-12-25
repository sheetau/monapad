"""Stage Monapad inputs and copy the release binary out of the Zed workspace."""

from collections import Counter
import filecmp
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def patch_series(directory):
    names = (directory / "series").read_text(encoding="utf8").splitlines()
    present = {path.relative_to(directory).as_posix() for path in directory.rglob("*.patch")}
    duplicates = sorted(name for name, count in Counter(names).items() if count > 1)
    missing = sorted(set(names) - present)
    unlisted = sorted(present - set(names))
    if not names or duplicates or missing or unlisted:
        raise ValueError(f"Invalid patch series: duplicates={duplicates}, missing={missing}, unlisted={unlisted}")
    return [directory / name for name in names]


def patch_inputs(directory):
    patches = patch_series(directory)
    digest = hashlib.sha256()
    paths = set()
    for patch in patches:
        data = patch.read_bytes()
        digest.update(patch.relative_to(directory).as_posix().encode() + b"\0" + data + b"\0")
        headers = re.findall(r"^--- (.+)\n\+\+\+ b/(.+)$", data.decode("utf8").replace("\r\n", "\n"), re.M)
        if not headers:
            raise ValueError(f"{patch.name}: expected a unified diff with b/ target paths")
        for old, name in headers:
            if old not in (f"a/{name}", "/dev/null"):
                raise ValueError(f"{patch.name}: unsupported rename {old} -> {name}")
            paths.add(name)
    return patches, paths, digest.hexdigest()


def prepare_patches(zed, revision, directory):
    """Always start from pinned Git objects. Publish only after the entire series applies."""
    patches, paths, signature = patch_inputs(directory)
    marker = zed / ".git/monapad-patches.json"
    previous = json.loads(marker.read_bytes()) if marker.exists() else {}
    hashes = previous.get("files", {})
    managed = sorted(paths.union(hashes))
    for name in managed:
        if (Path(name).anchor or ".." in Path(name).parts or ".git" in Path(name.lower()).parts
                or not (zed / name).resolve().is_relative_to(zed.resolve())):
            raise ValueError(f"Invalid patched source path: {name}")
    current = previous.get("revision") == revision and previous.get("signature") == signature
    if current and hashes.keys() == paths and all(
        (zed / name).is_file() and hashlib.sha256((zed / name).read_bytes()).hexdigest() == checksum
        for name, checksum in hashes.items()
    ):
        return

    git = ["git", "-C", zed, "-c", "core.longpaths=true"]
    tracked = set(subprocess.check_output(
        git + ["ls-tree", "-r", "--name-only", revision, "--", *managed]
    ).decode("utf8").splitlines())
    with tempfile.TemporaryDirectory(dir=zed.parent) as temporary:
        staging = Path(temporary)
        for name in sorted(tracked):
            target = staging / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(subprocess.check_output(git + ["show", revision + ":" + name]))
        # Even a cache nested in another checkout must apply paths from staging's root.
        env = {**os.environ, "GIT_CEILING_DIRECTORIES": str(staging.parent.resolve())}
        for patch in patches:
            result = subprocess.run(["git", "-c", "core.longpaths=true", "apply", patch.resolve()],
                                    cwd=staging, env=env, stderr=subprocess.PIPE)
            message = result.stderr.decode("utf8", errors="replace").strip()
            if result.returncode:
                raise ValueError(f"Cannot apply {patch.name} at {revision}: {message}")
            if message:
                print(f"{patch.name}: {message}", flush=True)
        staged_paths = {p.relative_to(staging).as_posix() for p in staging.rglob("*") if p.is_file()}
        if staged_paths != tracked | paths:
            raise ValueError(f"Unexpected patch outputs: {staged_paths ^ (tracked | paths)}")

        files = {}
        for name in managed:
            target = zed / name
            before = target.read_bytes() if target.exists() else b""
            staged = staging / name
            if not staged.is_file():
                # A patch that used to add this file was removed.
                if target.is_file() and hashes.get(name) == hashlib.sha256(before).hexdigest():
                    target.unlink()
                continue
            after = staged.read_bytes()
            if b"\r\n" in before:
                after = after.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
            if before != after or not target.exists():
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(after)
            if name in paths:
                files[name] = hashlib.sha256(after).hexdigest()
        state = json.dumps({"revision": revision, "signature": signature, "files": files}).encode()
        with tempfile.NamedTemporaryFile(dir=marker.parent, delete=False) as output:
            output.write(state)
        Path(output.name).replace(marker)


def sync_crate(source, zed):
    """Mirror build inputs, keeping obsolete files outside Cargo's source tree."""
    crate = zed / "crates/monapad_native"
    directories = ("src", "locales", "assets", "grammar")
    files = {crate / name: source / name for name in ("Cargo.toml", "build.rs", "monapad.rc")}
    files[crate / "monapad.ico"] = source / "assets/monapad.ico"
    for directory in directories:
        for src in (source / directory).rglob("*"):
            if src.is_file():
                files[crate / src.relative_to(source)] = src

    # A stale src/bin entry, module or include can make a warm build differ
    # from a fresh checkout. Keep unexpected files available for inspection.
    obsolete = [path for directory in directories for path in (crate / directory).rglob("*")
                if path.is_file() and path not in files]
    root = crate.resolve()
    if root != zed.resolve() / "crates/monapad_native":
        raise ValueError(f"Invalid generated crate root: {root}")
    for path in [*files, *obsolete]:
        if not path.resolve().is_relative_to(root):
            raise ValueError(f"Invalid generated crate path: {path}")
    if obsolete:
        archive = Path(tempfile.mkdtemp(prefix="monapad-obsolete-", dir=zed / ".git"))
        print(f"Preserving {len(obsolete)} obsolete build inputs in {archive}", flush=True)
        for path in obsolete:
            dest = archive / path.relative_to(crate)
            dest.parent.mkdir(parents=True, exist_ok=True)
            path.rename(dest)
    for dest, src in files.items():
        if not dest.exists() or dest.read_bytes() != src.read_bytes():
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dest)


def copy_release_executable(executable, destination, close_copy):
    """Replace a changed development binary only after a complete local copy."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists() and filecmp.cmp(executable, destination, shallow=False):
        return
    if destination.exists():
        close_copy(destination)
    with tempfile.TemporaryDirectory(dir=destination.parent) as staging:
        staged = Path(staging) / destination.name
        shutil.copy2(executable, staged)
        try:
            staged.replace(destination)
        except PermissionError as error:
            raise SystemExit(f"Close the running {destination.name} before replacing it.") from error
