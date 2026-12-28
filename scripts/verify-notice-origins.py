"""Verify the checked-in image notice sources against their original public bytes."""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
from hashlib import new as digest
from io import BytesIO
import json
from pathlib import Path
import tarfile
from time import sleep
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

root = Path(__file__).resolve().parents[1] / "third-party" / "package-notices"


def fetch(url):
    request = Request(url, headers={"User-Agent": "Ever-Pinler-Notice-Verifier"})
    for attempt in range(3):
        try:
            with urlopen(request, timeout=60) as response:
                return response.read()
        except (TimeoutError, URLError) as error:
            retryable = not isinstance(error, HTTPError) or error.code in (429, 500, 502, 503, 504)
            if attempt == 2 or not retryable:
                raise RuntimeError(f"Unable to read pinned source {url}") from error
            sleep(2 ** attempt)


def checked(bytes_, expected):
    if digest("sha256", bytes_).hexdigest() != expected:
        raise ValueError("Upstream bytes differ from the reviewed SHA-256")


def verify_compiled_artifact(binary, artifact):
    checked(binary, artifact["sha256"])
    headers = {"elf64le": b"\x7fELF\x02\x01\x01", "wasm": b"\0asm\x01\0\0\0"}
    if not binary.startswith(headers[artifact["format"]]) or not artifact["sourceMarkers"]:
        raise ValueError("Published artifact format or source markers differ")

    def span(record, length):
        offset = record["offset"]
        if (not record["component"] or not record["version"] or type(offset) is not int
                or type(length) is not int or offset < 0 or length < 1 or offset > len(binary) - length):
            raise ValueError("Invalid compiled component identity or byte range")
        return binary[offset:offset + length]

    for marker in artifact["sourceMarkers"]:
        text = marker["text"].encode()
        if span(marker, len(text)) != text:
            raise ValueError("Compiled source marker differs from the published artifact")
    for file in artifact.get("embeddedFiles", []):
        checked(span(file, file["length"]), file["sha256"])


def verify_package(record):
    data = fetch(record["tarball"])
    algorithm, expected = record["integrity"].split("-", 1)
    if base64.b64encode(digest(algorithm, data).digest()).decode() != expected:
        raise ValueError("Published package archive differs from its pinned release")
    with tarfile.open(fileobj=BytesIO(data), mode="r:gz") as archive:
        def package_file(path):
            member = archive.getmember("package/" + path)
            if not member.isfile():
                raise ValueError("Expected ordinary package file")
            with archive.extractfile(member) as stream:
                return stream.read()

        manifest = package_file("package.json")
        checked(manifest, record["manifestSha256"])
        parsed = json.loads(manifest)
        if (parsed["name"], parsed["version"]) != (record["name"], record["version"]):
            raise ValueError("Wrong package or version")
        if artifact := record.get("compiledArtifact"):
            verify_compiled_artifact(package_file(artifact["packagePath"]), artifact)
        if runtime := record.get("goRuntime"):
            binary = package_file(runtime["packagePath"])
            checked(binary, runtime["binarySha256"])
            version = runtime["version"].encode()
            if not binary.startswith(b"\x7fELF") or b"\0" + runtime["runtimeSymbol"].encode() + b"\0" not in binary:
                raise ValueError("Go runtime symbol is absent from the published ELF")
            if "buildInfoOffset" in runtime:
                start = runtime["buildInfoOffset"]
                if (not binary.startswith(b"\xff Go buildinf:", start) or not binary[start + 15] & 2
                        or not binary.startswith(bytes([len(version)]) + version, start + 32)):
                    raise ValueError("Go build information differs from the reviewed release")
            else:
                fmt = runtime["runtimeVersionString"]
                header = fmt["virtualAddress"].to_bytes(8, "little") + len(version).to_bytes(8, "little")
                if not binary.startswith(version, fmt["fileOffset"]) or not binary.startswith(header, fmt["headerOffset"]):
                    raise ValueError("Runtime version string differs from the reviewed release")
                pin = runtime["publisherVersionPin"]
                data = fetch(pin["url"])
                checked(data, pin["sha256"])
                if b"go" + data.strip() != version:
                    raise ValueError("Compiler version conflicts with publisher release pin")
        for notice in record["notices"]:
            if linked := notice.get("linkedBinary"):
                binary = package_file(linked["packagePath"])
                checked(binary, linked["sha256"])
                dependency = "\ndep\t{module}\t{version}\t{sum}\n".format(**linked).encode()
                symbol = b"\0" + linked["symbol"].encode() + b"\0"
                if not binary.startswith(b"\x7fELF") or dependency not in binary or symbol not in binary:
                    raise ValueError("Expected Go module identity is absent from the published ELF")
            for path, sha in notice.get("matchingFiles", {}).items():
                checked(package_file(path), sha)
            if "packagePath" in notice:
                lines = package_file(notice["packagePath"]).splitlines(keepends=True)
                segment = b"".join(lines[notice["startLine"] - 1:notice["endLine"]])
                if notice.get("publishedArchiveOnly"):
                    verify_vendored(segment, notice["sha256"])
                else:
                    checked(segment, notice["sha256"])


def verify_source(item):
    url, notices = item
    data = fetch(url)
    if "archiveSha256" in notices[0]:
        checked(data, notices[0]["archiveSha256"])
        with tarfile.open(fileobj=BytesIO(data), mode="r:*") as archive:
            for notice in notices:
                if notice["archiveSha256"] != notices[0]["archiveSha256"]:
                    raise ValueError("Conflicting source archive digests")
                if notice["kind"] == "go-runtime-release-notice":
                    with archive.extractfile("go/VERSION") as version_file:
                        if version_file.readline().strip().decode() != notice["sourceVersion"]:
                            raise ValueError("Go release archive has the wrong VERSION")
                member = archive.getmember(notice["archiveMember"])
                if not member.isfile():
                    raise ValueError("Expected ordinary upstream notice file")
                with archive.extractfile(member) as stream:
                    if "sourceStartLine" in notice or "sourceEndLine" in notice:
                        first, last = notice["sourceStartLine"], notice["sourceEndLine"]
                        lines = stream.readlines()
                        if not 1 <= first <= last <= len(lines):
                            raise ValueError("Invalid upstream notice line range")
                        contents = b"".join(lines[first - 1:last])
                    else:
                        contents = stream.read()
                    verify_vendored(contents, notice["sha256"])
                for path, sha in notice.get("matchingFiles", {}).items():
                    with archive.extractfile("package/" + path) as matched:
                        checked(matched.read(), sha)
    else:
        for notice in notices:
            verify_vendored(data, notice["sha256"])


def verify_vendored(data, sha):
    checked(data, sha)
    if (root / "texts" / (sha + ".txt")).read_bytes() != data:
        raise ValueError("Vendored notice differs from the public source")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--online", action="store_true", required=True,
                        help="download the pinned public package archives and cited notice files")
    parser.parse_args()
    packages = json.loads((root / "packages.json").read_text(encoding="utf-8"))
    sources = {}
    for package in packages:
        for notice in package["notices"]:
            if "url" in notice:
                sources.setdefault(notice["url"], []).append(notice)
    with ThreadPoolExecutor(max_workers=4) as workers:
        list(workers.map(verify_package, packages))
        list(workers.map(verify_source, sorted(sources.items())))
    print(f"Verified {len(packages)} published package archives and {len(sources)} original notice sources.")


if __name__ == "__main__":
    main()
