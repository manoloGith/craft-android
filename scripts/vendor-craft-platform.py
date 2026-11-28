#!/usr/bin/env python3
"""Vendor craft-libs' craft-platform at REV into vendor/craft-platform-<rev7>, patched for Android.

    scripts/vendor-craft-platform.py <full craft-libs commit>

Reads the crate from cargo's git checkout of craft-libs (run `cargo fetch` in the app first), makes
its Cargo.toml standalone (the workspace's values and git dependencies at REV), and applies the
Android patch: the clipboard's offer goes through arboard alone on Android
(src/clipboard/offer/android.rs) instead of the Wayland/X11 code its `cfg(unix)` let in.
"""
import glob, os, re, shutil, sys, tomllib

rev = sys.argv[1]
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
roots = glob.glob(os.path.expanduser(f"~/.cargo/git/checkouts/craft-libs-*/{rev[:7]}"))
if not roots:
    sys.exit(f"no cargo checkout of craft-libs at {rev[:7]}: run `cargo fetch` in the app first")
root = roots[0]
src = os.path.join(root, "crates/platform")
dst = os.path.join(here, f"vendor/craft-platform-{rev[:7]}")
shutil.rmtree(dst, ignore_errors=True)
shutil.copytree(src, dst)
for lic in ("LICENSE-MIT", "LICENSE-APACHE"):
    if os.path.exists(os.path.join(root, lic)):
        shutil.copy(os.path.join(root, lic), dst)

ws = tomllib.load(open(os.path.join(root, "Cargo.toml"), "rb"))["workspace"]
pkg, deps = ws["package"], ws["dependencies"]
toml = os.path.join(dst, "Cargo.toml")
s = open(toml).read()
for key in ("version", "edition", "license", "rust-version", "repository"):
    s = s.replace(f"{key}.workspace = true", f'{key} = "{pkg[key]}"', 1)
s = s.replace("[lints]\nworkspace = true\n", '[lints.rust]\nunsafe_code = "forbid"\n')
git = f'git = "https://github.com/storytold/craft-libs", rev = "{rev}"'

def inline(name, extra):
    d = deps[name]
    if isinstance(d, str):
        d = {"version": d}
    parts = []
    if "path" in d:
        parts.append(f'version = "{pkg["version"]}", {git}')
    elif "version" in d:
        parts.append(f'version = "{d["version"]}"')
    feats = list(d.get("features", [])) + extra
    if feats:
        parts.append("features = [" + ", ".join(f'"{f}"' for f in feats) + "]")
    if d.get("default-features") is False:
        parts.append("default-features = false")
    return "{ " + ", ".join(parts) + " }"

def repl(m):
    name, rest = m.group(1), m.group(2)
    extra = re.findall(r'"([^"]+)"', re.search(r"features\s*=\s*\[([^\]]*)\]", rest).group(1)) if "features" in rest else []
    opt = ", optional = true" if "optional = true" in rest else ""
    out = inline(name, extra)
    return f"{name} = {out[:-2]}{opt} }}"

s = re.sub(r'^([A-Za-z0-9_-]+) = \{ workspace = true([^}]*)\}', repl, s, flags=re.M)
s = f"# craft-android: craft-libs' craft-platform at {rev[:8]}, with the clipboard's offer on Android\n# (src/clipboard/offer/android.rs). Made by scripts/vendor-craft-platform.py.\n" + s
if "workspace = true" in s:
    sys.exit("a workspace dependency is left in Cargo.toml: extend the script")
open(toml, "w").write(s)

offer = os.path.join(dst, "src/clipboard/offer/mod.rs")
o = open(offer).read()
o = o.replace('#[cfg(all(unix, not(target_os = "macos")))]', '#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]')
o = o.replace("#[cfg(windows)]\nmod windows;\n", '#[cfg(windows)]\nmod windows;\n// craft-android: Android\'s clipboard through arboard\'s Android backend alone.\n#[cfg(target_os = "android")]\nmod android;\n', 1)
o = o.replace("#[cfg(windows)]\nuse self::windows as platform;", '#[cfg(windows)]\nuse self::windows as platform;\n#[cfg(target_os = "android")]\nuse self::android as platform;', 1)
o = o.replace('#[cfg(any(windows, target_os = "macos"))]', '#[cfg(any(windows, target_os = "macos", target_os = "android"))]')
if "mod android;" not in o:
    sys.exit("the offer module changed shape: patch it by hand")
open(offer, "w").write(o)
shutil.copy(os.path.join(here, "vendor/craft-platform-android-offer.rs"), os.path.join(dst, "src/clipboard/offer/android.rs"))

clip = os.path.join(dst, "src/clipboard.rs")
c = open(clip).read()
c = c.replace("\nmod offer;", '\n// craft-android: Android writes through arboard alone, so the formats beside it go unread there.\n#[cfg_attr(target_os = "android", allow(dead_code))]\nmod offer;', 1)
open(clip, "w").write(c)
print(f"vendored craft-platform at {rev[:7]} into {os.path.relpath(dst, here)}")
