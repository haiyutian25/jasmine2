"""Rebuild Jasmine's APK assets from pinned Alpine and Termux packages (Python 3.14)."""
import hashlib
import io
from pathlib import Path, PurePosixPath
import posixpath
import subprocess
import tarfile
import zipfile

PROJECT = Path(__file__).resolve().parents[2]
MAIN = PROJECT / "data/src/main"
CACHE = PROJECT / "build/linux-research"
ABIS = {"aarch64": "arm64-v8a", "x86_64": "x86_64"}
HASHES = {
    "alpine-minirootfs-3.25.1-aarch64.tar.gz": "ec3045bc27d4fdb0a6f4405f7f8a71058477832225c03f853f062e949d442964",
    "alpine-minirootfs-3.25.1-x86_64.tar.gz": "b1382140c8e6c1b83d2aa7a1e2f1ea96d049110e9e75f79ea64af63ec0fa5a53",
    "proot_5.1.107.106_aarch64.deb": "0ac16044ed235e085e9f18ad834ae96220ef46d60a81449b60a65aa18de7c5fa",
    "proot_5.1.107.106_x86_64.deb": "e7d830fac451b3af5de9b86fb1aa593d6b63cd3c31794b794342f80347e60dfc",
    "libtalloc_2.6.0_aarch64.deb": "9e1a28ccd53d96cf3f45ee51275f006f642cada4ee551dc38a1a96d4978d753d",
    "libtalloc_2.6.0_x86_64.deb": "55769ac31bb6ff4ac4ef3df9e12d4d78a48ac788047d3b45581bdcf577c93fff",
    "libandroid-shmem_0.7_aarch64.deb": "0da3a24d558b93c92bcf8d611e0826a99ff96e396b148e6cdf33b47c47c57ff6",
    "libandroid-shmem_0.7_x86_64.deb": "ffa9e4c87467b158b148d0ff92dda796aa038276c2075af3269cdcdb06f25797",
}
TERMUX = ["https://packages.termux.dev/apt/termux-main",
          "https://mirrors.tuna.tsinghua.edu.cn/termux/apt/termux-main",
          "https://mirrors.ustc.edu.cn/termux/apt/termux-main"]


def fetch(name, urls):
    path = CACHE / name
    for url in [None, *urls]:
        if url and subprocess.run(["curl", "-fsSL", "--max-time", "120", "-o", str(path), url]).returncode:
            continue
        if path.exists() and hashlib.sha256(path.read_bytes()).hexdigest() == HASHES[name]:
            return path
    raise ValueError(f"No verified download for {name}")


def deb_data(path):
    data = path.read_bytes()
    if not data.startswith(b"!<arch>\n"):
        raise ValueError(path)
    data = data[8:]
    while data:
        length = int(data[48:58])
        if data.startswith(b"data.tar."):
            return tarfile.open(fileobj=io.BytesIO(data[60:60+length]))
        data = data[60+length+length%2:]
    raise ValueError(path)


def native(arch, abi):
    out = MAIN / "jniLibs" / abi
    out.mkdir(parents=True, exist_ok=True)
    libs = {"bin/proot": "libproot.so", "libexec/proot/loader": "libproot-loader.so",
            "lib/libandroid-shmem.so": "libandroid-shmem.so", "lib/libtalloc.so.2.6.0": "libtalloc.so"}
    expected_machine = 183 if arch == "aarch64" else 62
    for name in HASHES:
        if not name.endswith(f"_{arch}.deb"):
            continue
        pkg = name.split("_")[0]
        group = pkg[:4] if pkg.startswith("lib") else pkg[:1]
        with deb_data(fetch(name, [f"{m}/pool/main/{group}/{pkg}/{name}" for m in TERMUX])) as deb:
            for entry in deb:
                path = entry.name.split("/usr/")[-1]
                if path == "share/doc/libandroid-shmem/copyright":
                    (MAIN / "assets/third_party/linux/libandroid-shmem.txt").write_bytes(deb.extractfile(entry).read())
                if path not in libs or not entry.isfile():
                    continue
                target = libs.pop(path)
                data = deb.extractfile(entry).read()
                if data[:5] != b"\x7fELF\x02" or int.from_bytes(data[18:20], "little") != expected_machine:
                    raise ValueError(path)
                # Android's native library extraction only installs lib*.so.
                if target in ("libproot.so", "libtalloc.so"):
                    if data.count(b"libtalloc.so.2\0") != 1:
                        raise ValueError("unexpected talloc SONAME")
                    data = data.replace(b"libtalloc.so.2\0", b"libtalloc.so\0\0\0")
                (out / target).write_bytes(data)
    if libs:
        raise ValueError(libs)


def alpine(arch, abi):
    name = f"alpine-minirootfs-3.25.1-{arch}.tar.gz"
    src = fetch(name, [f"https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/{arch}/{name}"])
    target = MAIN / "assets/linux" / f"{abi}.zip"
    target.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(src) as tar, zipfile.ZipFile(target, "w") as out:
        def add(path, data):
            out.writestr(zipfile.ZipInfo(path), data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)

        links = []
        for entry in sorted(tar, key=lambda item: item.name):
            path = PurePosixPath(entry.name)
            if path.is_absolute() or ".." in path.parts:
                raise ValueError(path)
            if not path.parts:
                continue
            if entry.issym():
                # Keep links relative and create them only after writing regular files.
                dest = entry.linkname
                if dest.startswith("/"):
                    dest = posixpath.relpath(dest, "/" + str(path.parent))
                links.append(f"{path}\t{dest}\n")
            elif entry.isdir():
                add(f"d/{path}/", b"")
            elif entry.isfile():
                prefix = "x" if entry.mode & 0o111 else "f"
                add(f"{prefix}/{path}", tar.extractfile(entry).read())
            else:
                raise ValueError(path)
        add("links", "".join(links).encode())
    print(abi, target.stat().st_size, hashlib.sha256(target.read_bytes()).hexdigest())


if __name__ == "__main__":
    CACHE.mkdir(parents=True, exist_ok=True)
    (MAIN / "assets/third_party/linux").mkdir(parents=True, exist_ok=True)
    for arch, abi in ABIS.items():
        native(arch, abi)
        alpine(arch, abi)
