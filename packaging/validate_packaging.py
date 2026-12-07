#!/usr/bin/env python3
"""Validate the packaging files of one release against the channels' published schemas.

Usage:
    python packaging/validate_packaging.py <release-dir> --version 2.0.0 --repository owner/name \
        [--schema-cache DIR] [--offline]

<release-dir> holds what packaging/render-all.ps1 wrote next to the release zip:
    deskuse-v<version>-win64.mcpb, server.json, deskuse.json,
    winget-manifests-v<version>.zip and DeskUse-v<version>-win64-universal.zip.

Schemas are downloaded from commit- or date-pinned URLs and must match the SHA-256 pinned
below; a mismatch means the published schema changed and must be reviewed by a person.
Only GET requests to the schema URLs are made; nothing is uploaded.
Needs: jsonschema, PyYAML.
"""

import argparse
import hashlib
import io
import json
import os
import re
import struct
import sys
import urllib.request
import zipfile

import jsonschema
import yaml

SCHEMAS = {
    # MCPB manifest 0.3 ("Current version" of MANIFEST.md, 2025-12-02).
    "mcpb": (
        "https://raw.githubusercontent.com/modelcontextprotocol/mcpb/"
        "257af308122753c311825523d19e8c939aeaccc5/schemas/mcpb-manifest-v0.3.schema.json",
        "3a0ac9d845711a1b9b17dfa5a52f8b60628239d6a86a9db417206a9efc78592d",
    ),
    # Official MCP Registry server.json, current dated schema.
    "server": (
        "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
        "3fba09590c99f61735d234822279f4223fab9e300c0a81e81c91ab62a4114de0",
    ),
    "scoop": (
        "https://raw.githubusercontent.com/ScoopInstaller/Scoop/"
        "79669717fe3e53ba642ec073a45bbe53acb77b8e/schema.json",
        "64ec829c70758d3fba2c8c168a5901a64408a6493efda25f172b0fe4505caac0",
    ),
}
WINGET_COMMIT = "dafe5e7795c6b36e2a8cea86aa9fddec898df795"
for _kind, _sha in (
    ("installer", "2caa4cd3a630c284b5ef750522e2e5861f751f376180b89cd29873eb30504ef4"),
    ("defaultLocale", "734c069c82470e3436d274fb381bfbe03e22f8fbfae2d2dd50df7dc055a3e061"),
    ("locale", "7d55396c4b88ce2165692d71685eab93189ba24cb20368b3903965d6f91c267a"),
    ("version", "5c9fa37ebe70dd410114157d31e4d9e84451b2bb8890e1c4345b4c690406ee1a"),
):
    SCHEMAS["winget-" + _kind] = (
        "https://raw.githubusercontent.com/microsoft/winget-cli/%s/schemas/JSON/manifests/"
        "v1.28.0/manifest.%s.1.28.0.json" % (WINGET_COMMIT, _kind),
        _sha,
    )

TOKEN = re.compile(r"@@[A-Z0-9_]+@@")
errors = []


def fail(msg):
    errors.append(msg)
    print("FAIL  " + msg)


def ok(msg):
    print("ok    " + msg)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def load_schema(name, cache, offline):
    url, pinned = SCHEMAS[name]
    path = os.path.join(cache, name + ".json") if cache else None
    data = None
    if path and os.path.exists(path):
        with open(path, "rb") as f:
            data = f.read()
    if data is None or sha256(data) != pinned:
        if offline:
            raise SystemExit("schema %s not in cache (or changed) and --offline was given" % name)
        req = urllib.request.Request(url, headers={"User-Agent": "packaging-validator"})
        with urllib.request.urlopen(req, timeout=30) as r:
            data = r.read()
        if path:
            os.makedirs(cache, exist_ok=True)
            with open(path, "wb") as f:
                f.write(data)
    if sha256(data) != pinned:
        raise SystemExit(
            "schema %s changed upstream (sha256 %s, pinned %s): review %s and update the pin"
            % (name, sha256(data), pinned, url)
        )
    return json.loads(data.decode("utf-8-sig"))


def validate(instance, schema, what):
    validator_cls = jsonschema.validators.validator_for(schema)
    v = validator_cls(schema, format_checker=validator_cls.FORMAT_CHECKER)
    errs = sorted(v.iter_errors(instance), key=lambda e: list(e.absolute_path))
    for e in errs:
        fail("%s: %s at /%s" % (what, e.message, "/".join(str(p) for p in e.absolute_path)))
    if not errs:
        ok("%s is valid against its schema" % what)


class StringLoader(yaml.SafeLoader):
    """YAML loader that keeps dates, numbers and versions as strings (as winget reads them)."""


StringLoader.yaml_implicit_resolvers = {
    k: [(tag, rx) for tag, rx in v if tag in ("tag:yaml.org,2002:bool", "tag:yaml.org,2002:null")]
    for k, v in yaml.SafeLoader.yaml_implicit_resolvers.items()
}


def png_size(data):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return struct.unpack(">II", data[16:24])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("release_dir")
    ap.add_argument("--version", required=True)
    ap.add_argument("--repository", required=True)
    ap.add_argument("--schema-cache", default="")
    ap.add_argument("--offline", action="store_true")
    a = ap.parse_args()
    ver, repo = a.version, a.repository
    owner, name = repo.split("/")
    d = a.release_dir
    base = "https://github.com/%s/releases/download/v%s/" % (repo, ver)

    zip_name = "DeskUse-v%s-win64-universal.zip" % ver
    mcpb_name = "deskuse-v%s-win64.mcpb" % ver
    with open(os.path.join(d, zip_name), "rb") as f:
        zip_hash = sha256(f.read())
    with open(os.path.join(d, mcpb_name), "rb") as f:
        mcpb_bytes = f.read()
    mcpb_hash = sha256(mcpb_bytes)

    for fn in ("server.json", "deskuse.json"):
        with open(os.path.join(d, fn), "rb") as f:
            raw = f.read()
        if raw.startswith(b"\xef\xbb\xbf"):
            fail(fn + " has a BOM")
        if TOKEN.search(raw.decode("utf-8")):
            fail(fn + " still contains a template token")

    # ---- MCPB -------------------------------------------------------------------------
    z = zipfile.ZipFile(io.BytesIO(mcpb_bytes))
    names = z.namelist()
    for n in names:
        if "\\" in n:
            fail("mcpb entry with backslash: " + n)
    for required in ("manifest.json", "icon.png", "server/deskuse.exe",
                     "server/deskuse-tsfunnel.exe", "LICENSE.txt",
                     "THIRD-PARTY-LICENSES-rust.txt", "THIRD-PARTY-LICENSES-go.txt"):
        if required not in names:
            fail("mcpb lacks " + required)
    manifest = json.loads(z.read("manifest.json").decode("utf-8"))
    validate(manifest, load_schema("mcpb", a.schema_cache, a.offline), "mcpb manifest.json")
    if manifest.get("version") != ver:
        fail("mcpb version %r != %r" % (manifest.get("version"), ver))
    if manifest["server"]["type"] != "binary" or manifest.get("compatibility", {}).get("platforms") != ["win32"]:
        fail("mcpb must be a binary server for win32 only")
    if manifest["server"]["mcp_config"].get("args") != ["serve", "--stdio"]:
        fail("mcpb must start 'serve --stdio'")
    if manifest["server"]["entry_point"] not in names:
        fail("mcpb entry_point is not in the bundle")
    if [t["name"] for t in manifest.get("tools", [])] != ["deskuse"] or manifest.get("tools_generated"):
        fail("mcpb tools must be exactly ['deskuse'] with tools_generated false")
    size = png_size(z.read("icon.png")) if "icon.png" in names else None
    if size != (512, 512):
        fail("mcpb icon.png is not a 512x512 PNG: %r" % (size,))
    if TOKEN.search(json.dumps(manifest)):
        fail("mcpb manifest still contains a template token")
    ok("mcpb structure (%d entries)" % len(names))

    # ---- MCP Registry server.json -------------------------------------------------------
    with open(os.path.join(d, "server.json"), encoding="utf-8") as f:
        server = json.load(f)
    validate(server, load_schema("server", a.schema_cache, a.offline), "server.json")
    if server.get("name") != "io.github.%s/%s" % (owner, name):
        fail("server.json name %r" % server.get("name"))
    if not 1 <= len(server.get("description", "")) <= 100:
        fail("server.json description must be 1-100 characters")
    for p in server.get("packages", []):
        ident = p.get("identifier", "")
        if p.get("registryType") != "mcpb" or "registryBaseUrl" in p:
            fail("server.json package must be mcpb without registryBaseUrl")
        if ident != base + mcpb_name or "mcp" not in ident.lower():
            fail("server.json identifier %r" % ident)
        if p.get("fileSha256") != mcpb_hash:
            fail("server.json fileSha256 does not match the .mcpb")
        if p.get("transport", {}).get("type") != "stdio":
            fail("server.json transport must be stdio")
    ok("server.json registry rules (name, description length, mcpb URL and hash)")

    # ---- Scoop ------------------------------------------------------------------------
    with open(os.path.join(d, "deskuse.json"), encoding="utf-8") as f:
        scoop = json.load(f)
    validate(scoop, load_schema("scoop", a.schema_cache, a.offline), "deskuse.json (Scoop)")
    arch = scoop["architecture"]["64bit"]
    if arch["url"] != base + zip_name or arch["hash"] != zip_hash:
        fail("Scoop url/hash do not match the release zip")
    auto = scoop["autoupdate"]["architecture"]["64bit"]["url"]
    if auto.replace("$version", ver) != base + zip_name:
        fail("Scoop autoupdate URL does not reproduce the release URL")
    if scoop.get("version") != ver:
        fail("Scoop version")
    ok("Scoop url, hash, autoupdate pattern")

    # ---- winget -----------------------------------------------------------------------
    wz = zipfile.ZipFile(os.path.join(d, "winget-manifests-v%s.zip" % ver))
    kinds = {}
    for n in wz.namelist():
        text = wz.read(n).decode("utf-8")
        if text.startswith("﻿"):
            fail(n + " has a BOM")
        if TOKEN.search(text):
            fail(n + " still contains a template token")
        doc = yaml.load(text, Loader=StringLoader)
        kind = doc.get("ManifestType")
        schema_name = "winget-" + kind
        if schema_name not in SCHEMAS:
            fail("%s: unknown ManifestType %r" % (n, kind))
            continue
        validate(doc, load_schema(schema_name, a.schema_cache, a.offline), n)
        if doc.get("ManifestVersion") != "1.28.0" or doc.get("PackageVersion") != ver:
            fail(n + ": ManifestVersion/PackageVersion")
        kinds.setdefault(kind, []).append(doc)
        if not n.startswith("manifests/") or "/%s/" % ver not in n:
            fail(n + ": not in the winget-pkgs folder layout")
    if sorted(kinds) != ["defaultLocale", "installer", "locale", "version"] or len(kinds["locale"]) != 2:
        fail("winget set must have version, installer, defaultLocale and two locale manifests")
    else:
        ids = {doc["PackageIdentifier"] for docs in kinds.values() for doc in docs}
        if len(ids) != 1:
            fail("winget PackageIdentifier differs between files: %r" % ids)
        inst = kinds["installer"][0]["Installers"][0]
        if inst["InstallerUrl"] != base + zip_name or inst["InstallerSha256"].lower() != zip_hash:
            fail("winget InstallerUrl/InstallerSha256 do not match the release zip")
        if sorted(doc["PackageLocale"] for doc in kinds["locale"]) != ["ja-JP", "zh-CN"]:
            fail("winget locales must be zh-CN and ja-JP")
        ok("winget set (%s), URL and hash" % ids.pop())

    if errors:
        print("%d problem(s)" % len(errors))
        return 1
    print("all packaging checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
