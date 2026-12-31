#!/usr/bin/env python3
"""Membuat Alunify.apk tanpa Android Studio.

Butuh (Ubuntu): aapt apksigner zipalign dalvik-exchange libandroid-23-java, JDK, pip ziglang,
serta Rust dengan target aarch64-linux-android.
"""
import os
import re
import secrets
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

import axml

HERE = Path(__file__).resolve().parent
JAR = "/usr/lib/android-sdk/platforms/android-23/android.jar"
OUT = Path(os.environ.get("ALUN_BUILD", HERE / "build"))
KEY = HERE / "alun-signing.keystore"
PASS_FILE = HERE / "signing-password.txt"


def run(*a, **k):
    subprocess.run([str(x) for x in a], check=True, **k)


def native():
    """Inti Rust. Pustaka sistem Android hanya disebut namanya, isinya disediakan HP."""
    lib = OUT / "sys"
    lib.mkdir(parents=True, exist_ok=True)
    tools = OUT / "tools"
    tools.mkdir(exist_ok=True)
    zig = f'exec "{sys.executable}" -m ziglang'
    for name, line in {"cc": f'{zig} cc -target aarch64-linux-musl -DNDEBUG "$@"', "ar": f'{zig} ar "$@"', "ld": f'{zig} ld.lld "$@"'}.items():
        # Target dari cargo dibuang: potongan C-nya tidak memakai pustaka sistem, jadi header musl cukup.
        drop = 'for a do shift; case "$a" in --target=*|-g3) ;; *) set -- "$@" "$a";; esac; done\n' if name == "cc" else ""
        if name == "ld":
            # --as-needed dibuang supaya libc dkk. tetap tercatat, karena pustaka tiruan di sini memang kosong.
            drop = '[ "$1" = -flavor ] && shift 2\nfor a do shift; case "$a" in --as-needed) ;; *) set -- "$@" "$a";; esac; done\n'
        (tools / name).write_text("#!/bin/sh\n" + drop + line + "\n")
        (tools / name).chmod(0o755)
    (OUT / "empty.c").write_text("")
    # Alunify berhenti saat ada kesalahan fatal, jadi pelacak tumpukan cukup dijawab "tidak ada".
    (OUT / "unwind.c").write_text(
        "int _Unwind_Backtrace(void*a,void*b){return 5;}\n"
        "void*_Unwind_GetIP(void*c){return 0;}\nvoid*_Unwind_GetIPInfo(void*c,int*b){if(b)*b=0;return 0;}\n"
        "void*_Unwind_GetCFA(void*c){return 0;}\nvoid*_Unwind_FindEnclosingFunction(void*c){return 0;}\n"
        "void*_Unwind_GetTextRelBase(void*c){return 0;}\nvoid*_Unwind_GetDataRelBase(void*c){return 0;}\n"
        "void*_Unwind_GetRegionStart(void*c){return 0;}\nvoid*_Unwind_GetLanguageSpecificData(void*c){return 0;}\n"
        "void _Unwind_SetGR(void*c,int i,void*v){}\nvoid _Unwind_SetIP(void*c,void*v){}\n"
        "void _Unwind_DeleteException(void*e){}\nvoid _Unwind_Resume(void*e){__builtin_trap();}\n"
        "int _Unwind_RaiseException(void*e){__builtin_trap();}\n")
    run(tools / "cc", "-c", "-O2", "-fPIC", OUT / "unwind.c", "-o", OUT / "unwind.o")
    (lib / "libunwind.a").unlink(missing_ok=True)
    run(tools / "ar", "rcs", lib / "libunwind.a", OUT / "unwind.o")
    run(tools / "cc", "-c", "-fPIC", OUT / "empty.c", "-o", OUT / "empty.o")
    for n in ("c", "m", "dl", "log"):
        run(tools / "ld", "-shared", "-soname", f"lib{n}.so", OUT / "empty.o", "-o", lib / f"lib{n}.so")
    env = dict(os.environ, CC_aarch64_linux_android=str(tools / "cc"), AR_aarch64_linux_android=str(tools / "ar"),
               CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=str(tools / "ld"),
               CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS=" ".join(
                   ["-Clinker-flavor=ld.lld", f"-Lnative={lib}", "-Clink-arg=-zmax-page-size=16384", "-Clink-arg=-zundefs"]),
               CARGO_TARGET_DIR=str(OUT / "cargo"))
    run("cargo", "build", "--release", "--target", "aarch64-linux-android", cwd=HERE.parent / "mobile", env=env)
    return OUT / "cargo/aarch64-linux-android/release/libalun.so"


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    so = native()
    gen, classes = OUT / "gen", OUT / "classes"
    for d in (gen, classes):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir()
    # aapt hanya mengurus resource; manifes sebenarnya disusun axml.py.
    plain = OUT / "AndroidManifest.xml"
    text = (HERE / "AndroidManifest.xml").read_text()
    for a in ("networkSecurityConfig", "foregroundServiceType"):
        text = re.sub(rf'\s+android:{a}="[^"]*"', "", text)
    plain.write_text(text.replace("|density", ""))
    raw = OUT / "raw.apk"
    run("aapt", "package", "-f", "-m", "-J", gen, "-M", plain, "-S", HERE / "res", "-I", JAR, "-F", raw, "--output-text-symbols", OUT)
    refs = {}
    for line in (OUT / "R.txt").read_text().splitlines():
        kind, group, name, value = line.split(" ", 3)
        if kind == "int":
            refs[f"{group}/{name}"] = int(value, 16)
    src = [str(p) for d in (gen, HERE / "java") for p in d.rglob("*.java")]
    stubs = OUT / "stubs"
    stubs.mkdir(exist_ok=True)
    java = ["javac", "-nowarn", "-Xlint:-options", "-source", "8", "-target", "8", "-bootclasspath"]
    run(*java, JAR, "-d", stubs, *(HERE / "stubs").rglob("*.java"))
    run(*java, f"{stubs}:{JAR}", "-d", classes, *src)
    run("dalvik-exchange", "--dex", "--min-sdk-version=29", f"--output={OUT / 'classes.dex'}", classes)
    mixed, aligned = OUT / "mixed.apk", OUT / "aligned.apk"
    with zipfile.ZipFile(raw) as a, zipfile.ZipFile(mixed, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("AndroidManifest.xml", axml.build(HERE / "AndroidManifest.xml", refs))
        for i in a.infolist():
            if i.filename != "AndroidManifest.xml":
                # Android 11 ke atas menolak daftar resource yang dikompres.
                keep = i.filename.endswith((".arsc", ".png"))
                z.writestr(i.filename, a.read(i), zipfile.ZIP_STORED if keep else zipfile.ZIP_DEFLATED)
        z.write(OUT / "classes.dex", "classes.dex")
        z.write(so, "lib/arm64-v8a/libalun.so")
    aligned.unlink(missing_ok=True)
    run("zipalign", "-p", "4", mixed, aligned)
    # Kunci dan kata sandinya sengaja tidak ikut ke GitHub. Kalau belum ada, dibuatkan yang baru.
    if not PASS_FILE.exists():
        if KEY.exists():
            sys.exit(f"{KEY.name} ada, tetapi {PASS_FILE.name} tidak ditemukan.")
        PASS_FILE.write_text(secrets.token_urlsafe(24))
    password = f"file:{PASS_FILE}"
    if not KEY.exists():
        run("keytool", "-genkeypair", "-keystore", KEY, "-storetype", "PKCS12", "-storepass:file", PASS_FILE, "-alias", "alun",
            "-keyalg", "RSA", "-keysize", "3072", "-validity", "10950", "-dname", "CN=Alun")
    apk = OUT / "Alunify.apk"
    run("apksigner", "sign", "--ks", KEY, "--ks-pass", password, "--out", apk, aligned)
    run("apksigner", "verify", "--min-sdk-version", "29", apk)
    print("Jadi:", apk, apk.stat().st_size, "byte")


main()
