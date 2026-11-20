#!/usr/bin/env python3
"""Shared, native-platform CI commands; requires Python 3.12, rustup, curl and tar."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib


ROOT = Path(__file__).resolve().parent.parent
ARCHIVE = "fefw-assets-data.tar.zst"


def run(*command, env=None):
    subprocess.run(command, cwd=ROOT, env=env, check=True)


def configuration():
    config = json.loads((ROOT / ".ci/config.json").read_text())
    catalog = config["catalog"]
    if config["toolchain"] != "stable":
        raise ValueError("CI must follow the current stable compiler")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", catalog["repository"]):
        raise ValueError("invalid catalog repository")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+", catalog["tag"]):
        raise ValueError("invalid catalog tag")
    if not re.fullmatch(r"[0-9a-f]{64}", catalog["sha256"]):
        raise ValueError("invalid catalog SHA-256")
    mirror = config.get("cnb_catalog")
    if mirror and (
        not re.fullmatch(r"[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)+", mirror["repository"])
        or not re.fullmatch(r"[0-9a-f]{40}", mirror["commit"])
    ):
        raise ValueError("invalid CNB catalog attachment location")
    return config


def cargo(toolchain, *args):
    run("cargo", f"+{toolchain}", *args)


def download(url, destination=None, token="", accept="application/octet-stream"):
    # Keep the bearer token out of argv, exception messages, and process listings.
    if any(char in token for char in '\r\n"\\'):
        raise ValueError("invalid catalog token")
    headers = f'header = "Accept: {accept}"\n'
    if token:
        headers += f'header = "Authorization: Bearer {token}"\n'
    command = [
        "curl",
        "--config",
        "-",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--retry",
        "3",
        "--max-time",
        "600",
    ]
    if destination:
        command.extend(["--output", str(destination)])
    command.append(url)
    return subprocess.run(
        command, input=headers, text=True, capture_output=True, check=True
    ).stdout


def download_catalog(config, destination):
    mirror = config.get("cnb_catalog")
    if mirror and (repository := os.environ.get("CNB_REPO_SLUG")):
        cnb_token = os.environ.get("CNB_TOKEN")
        if not cnb_token:
            raise ValueError("CNB catalog download requires the temporary build token")
        if repository.lower() != mirror["repository"].lower():
            raise ValueError("CNB catalog must belong to the current build repository")
        download(
            f"https://api.cnb.cool/{repository}/-/commit-assets/download/{mirror['commit']}/{ARCHIVE}",
            destination,
            token=cnb_token,
        )
        return
    source = config["catalog"]
    token = (
        os.environ.get("FEFW_CATALOG_TOKEN")
        or os.environ.get("GH_TOKEN")
        or os.environ.get("GITHUB_TOKEN", "")
    )
    if token:
        api = f"https://api.github.com/repos/{source['repository']}"
        release = json.loads(
            download(
                f"{api}/releases/tags/{source['tag']}",
                token=token,
                accept="application/vnd.github+json",
            )
        )
        asset = next(
            (item for item in release.get("assets", []) if item.get("name") == ARCHIVE),
            None,
        )
        if not asset or type(asset.get("id")) is not int:
            raise ValueError("pinned release does not contain the catalog archive")
        download(f"{api}/releases/assets/{asset['id']}", destination, token=token)
    else:
        url = f"https://github.com/{source['repository']}/releases/download/{source['tag']}/{ARCHIVE}"
        download(url, destination)


def catalog(config):
    """Check every cache hit before extraction; the pinned digest is authoritative."""
    cache = ROOT / ".cache"
    cache.mkdir(exist_ok=True)
    archive = cache / ARCHIVE
    if not archive.exists():
        part = archive.with_suffix(".download")
        try:
            download_catalog(config, part)
            part.replace(archive)
        finally:
            part.unlink(missing_ok=True)
    with archive.open("rb") as source:
        actual = hashlib.file_digest(source, "sha256").hexdigest()
    if actual != config["catalog"]["sha256"]:
        raise ValueError(
            "catalog SHA-256 mismatch; remove the bad cache entry before retrying"
        )
    run("tar", "-xf", str(archive), "-C", str(ROOT / "crates/fefw-assets"))
    cargo(
        config["toolchain"],
        "run",
        "--locked",
        "--quiet",
        "-p",
        "fefw-extractor",
        "--",
        "data",
        "verify",
        "--archive",
        str(archive),
    )


def fast(config):
    toolchain = config["toolchain"]
    run(
        "rustup",
        "toolchain",
        "install",
        toolchain,
        "--profile",
        "minimal",
        "--component",
        "rustfmt",
    )
    cargo(toolchain, "fmt", "--all", "--check")
    # Inspect the committed change as well as the local working tree.
    run("git", "show", "--format=", "--check", "HEAD")
    run("git", "diff", "--check")
    run("actionlint", "-shellcheck=")
    environment = os.environ.copy()
    environment.pop("DISPLAY", None)
    run(
        "uv",
        "run",
        "--project",
        "tools",
        "--frozen",
        "python",
        "-m",
        "unittest",
        "discover",
        "-s",
        "tools/tests",
        "-p",
        "test_*.py",
        env=environment,
    )


def platform(config, expected_host):
    toolchain = config["toolchain"]
    run(
        "rustup",
        "toolchain",
        "install",
        toolchain,
        "--profile",
        "minimal",
        "--component",
        "clippy",
    )
    version = subprocess.check_output(["rustc", f"+{toolchain}", "-vV"], text=True)
    if f"host: {expected_host}\n" not in version:
        raise ValueError(f"runner must execute natively on {expected_host}")
    catalog(config)
    cargo(
        toolchain,
        "clippy",
        "--locked",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    )
    cargo(toolchain, "test", "--locked", "--workspace", "--all-targets")
    if expected_host == "x86_64-unknown-linux-gnu":
        cargo(toolchain, "test", "--locked", "--workspace", "--doc")
    cargo(toolchain, "build", "--locked", "--bin", "fefw-ui", "--bin", "fefw-editor")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("config", "fast", "platform", "linux"))
    parser.add_argument(
        "--expected-host",
        choices=(
            "x86_64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
            "aarch64-apple-darwin",
        ),
    )
    args = parser.parse_args()
    config = configuration()
    if args.command == "config":
        values = {
            "toolchain": config["toolchain"],
            **{f"catalog-{key}": value for key, value in config["catalog"].items()},
        }
        if output := os.environ.get("GITHUB_OUTPUT"):
            with open(output, "a") as destination:
                for key, value in values.items():
                    destination.write(f"{key}={value}\n")
        print(json.dumps(values))
    elif args.command == "fast":
        fast(config)
    elif args.command == "platform":
        if not args.expected_host:
            parser.error("platform requires --expected-host")
        platform(config, args.expected_host)
    else:
        fast(config)
        platform(config, "x86_64-unknown-linux-gnu")
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())
        msrv = workspace["workspace"]["package"]["rust-version"]
        run("rustup", "toolchain", "install", msrv, "--profile", "minimal")
        cargo(msrv, "test", "--locked", "--workspace")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"CI failed: {error}", file=sys.stderr)
        raise SystemExit(1)
