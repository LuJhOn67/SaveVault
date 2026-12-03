r"""Souls games (Elden Ring, Nightreign, Dark Souls, Sekiro, Armored Core 6) keep saves in a
folder named after the Steam account. This script shows your Steam IDs and puts a save into
the folder of the account you want.

    python souls_steamid.py                 # Steam accounts + souls saves on this PC
    python souls_steamid.py move Nightreign # copy the save into the signed-in account's folder
    python souls_steamid.py move Nightreign --from 7656119xxxxxxxxxx --to 7656119yyyyyyyyyy
    python souls_steamid.py move Nightreign --swap   # ...and change the Steam ID inside the save
    python souls_steamid.py swap path\to\NR0000.sl2 [--to ID] [--from ID] [--out new.sl2]

`move` only copies. The old folder stays as it is, and anything already in the target folder is
copied to "<folder>_before-move_<time>" first. `swap` keeps a copy of the file it changes.

Changing the ID inside the file works for Elden Ring (ER0000.sl2) and Nightreign (NR0000.sl2).
Before changing anything it checks the file's own checksums; if they don't match what the script
expects, it stops and changes nothing. Standard library only (souls_crypto.py has the AES).
"""

import argparse
import collections
import datetime
import hashlib
import os
import struct
import re
import shutil
import sys
import winreg

STEAM64_BASE = 76561197960265728

# Folder under %APPDATA% (or Documents) -> name shown to the user.
GAMES = {
    "EldenRing": "Elden Ring",
    "Nightreign": "Elden Ring Nightreign",
    "DarkSoulsIII": "Dark Souls III",
    "DarkSoulsII": "Dark Souls II: Scholar of the First Sin",
    "Sekiro": "Sekiro",
    "ArmoredCore6": "Armored Core VI",
}
DOCS_GAMES = {r"NBGI\DARK SOULS REMASTERED": "Dark Souls Remastered"}


def reg_value(path, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return None


def steam_dir():
    p = reg_value(r"Software\Valve\Steam", "SteamPath")
    return os.path.normpath(p) if p else None


def to64(n):
    """Account id (small number) or SteamID64 -> SteamID64."""
    n = int(n)
    return n if n >= STEAM64_BASE else n + STEAM64_BASE


def accounts():
    """{steamid64: {"login":..., "name":..., "recent": bool}} from Steam's loginusers.vdf."""
    out = {}
    d = steam_dir()
    if not d:
        return out
    try:
        text = open(os.path.join(d, "config", "loginusers.vdf"), encoding="utf-8", errors="replace").read()
    except OSError:
        return out
    for sid, body in re.findall(r'"(\d{17})"\s*\{(.*?)\}', text, re.S):
        get = lambda key: (re.search(rf'"{key}"\s*"([^"]*)"', body, re.I) or [None, ""])[1]
        out[int(sid)] = {"login": get("AccountName"), "name": get("PersonaName"), "recent": get("MostRecent") == "1"}
    return out


def active_account():
    """The account signed in to Steam right now (or last time), as SteamID64."""
    a = reg_value(r"Software\Valve\Steam\ActiveProcess", "ActiveUser")
    if a:
        return to64(a)
    for sid, info in accounts().items():
        if info["recent"]:
            return sid
    return None


def game_dirs():
    """[(short name, display name, folder)] for souls games that have a save folder here."""
    found = []
    appdata = os.environ.get("APPDATA", "")
    docs = os.path.join(os.environ.get("USERPROFILE", ""), "Documents")
    for key, name in GAMES.items():
        p = os.path.join(appdata, key)
        if os.path.isdir(p):
            found.append((key, name, p))
    for key, name in DOCS_GAMES.items():
        p = os.path.join(docs, key)
        if os.path.isdir(p):
            found.append((key.split("\\")[-1], name, p))
    return found


def id_folders(game_dir):
    """Sub-folders named with a Steam id: [(folder name, steamid64)]."""
    out = []
    for f in sorted(os.listdir(game_dir)):
        if os.path.isdir(os.path.join(game_dir, f)) and re.fullmatch(r"\d{5,20}", f):
            out.append((f, to64(f)))
    return out


def who(sid, accs, active):
    info = accs.get(sid)
    label = f'{info["name"]} ({info["login"]})' if info else "not an account on this PC"
    return label + ("  <- signed in now" if sid == active else "")


def cmd_list():
    accs, active = accounts(), active_account()
    print("Steam accounts on this PC:")
    if not accs:
        print("  none found (is Steam installed?)")
    for sid, info in accs.items():
        print(f"  {sid}  {info['name']} ({info['login']}){'  <- signed in now' if sid == active else ''}")
    print()
    games = game_dirs()
    if not games:
        print("No souls game saves found.")
    for short, name, path in games:
        print(f"{name}  [{short}]  {path}")
        folders = id_folders(path)
        if not folders:
            print("  (no account folders yet: play once to make one)")
        for f, sid in folders:
            files = [x for x in os.listdir(os.path.join(path, f)) if x.lower().endswith(".sl2")]
            print(f"  {f}  {who(sid, accs, active)}  {', '.join(files) or '(no save file)'}")
        print()


def folder_name_for(game_dir, sid):
    """Same style as the folders already there: SteamID64, or the short account id."""
    existing = id_folders(game_dir)
    if existing and len(existing[0][0]) < 17:
        return str(sid - STEAM64_BASE)
    return str(sid)


def cmd_move(game, src, dst, swap=False):
    match = [g for g in game_dirs() if g[0].lower() == game.lower() or g[1].lower() == game.lower()]
    if not match:
        sys.exit(f"No save folder for {game}. Run without arguments to see the names.")
    short, name, path = match[0]
    folders = id_folders(path)
    dst = to64(dst) if dst else active_account()
    if not dst:
        sys.exit("Couldn't tell which Steam account is signed in. Use --to <SteamID64>.")
    if src:
        src_sid = to64(src)
    else:
        others = [sid for _, sid in folders if sid != dst]
        if len(others) != 1:
            sys.exit(f"{name} has {len(others)} other account folders. Pick one with --from <id>.")
        src_sid = others[0]
    if src_sid == dst:
        sys.exit("The save is already in that account's folder. Nothing to do.")
    src_dir = next((os.path.join(path, f) for f, sid in folders if sid == src_sid), None)
    if not src_dir:
        sys.exit(f"No folder for {src_sid} in {path}.")
    dst_dir = os.path.join(path, folder_name_for(path, dst))
    if os.path.isdir(dst_dir) and os.listdir(dst_dir):
        keep = f"{dst_dir}_before-move_{datetime.datetime.now():%Y-%m-%d_%H-%M-%S}"
        shutil.copytree(dst_dir, keep)
        print(f"The saves that were there are kept in {keep}")
    os.makedirs(dst_dir, exist_ok=True)
    for f in os.listdir(src_dir):
        if f.lower() == "steam_autocloud.vdf":
            continue  # belongs to the old account's Steam Cloud
        s, d = os.path.join(src_dir, f), os.path.join(dst_dir, f)
        if os.path.isdir(s):
            shutil.copytree(s, d, dirs_exist_ok=True)
        else:
            shutil.copy2(s, d)
    print(f"Copied the {name} save from {src_sid} to {dst_dir}")
    if not swap:
        print("Note: the old account's ID is still written inside the save file. If the game says the save")
        print("is broken, run this again with --swap (Elden Ring and Nightreign).")
        return
    # The originals are still in the old folder, so no extra copy is needed here.
    for f in sorted(os.listdir(dst_dir)):
        low = f.lower()
        if low.endswith(".sl2") or low.endswith(".sl2.bak"):
            try:
                swap_file(os.path.join(dst_dir, f), dst, src_sid, keep_copy=False)
            except SwapError as e:
                print(f"{f}: not changed: {e}")
    print("Turn off Steam Cloud for the game first if it puts the old save back.")


# ------------------------------------------------------------------ the ID inside the save file

NR_KEY = bytes.fromhex("18F6326605BD178A5524523AC0A0C609")
ER_SLOT_STRIDE = 0x280010
ER_SLOT_SIZE = 0x280000
ER_GENERAL = (0x019003A0, 0x1800)  # (checksum offset, data size)


class SwapError(Exception):
    pass


def steam_range(n):
    return STEAM64_BASE <= n <= 76561202255233023


def id_bytes(sid):
    return struct.pack("<Q", sid)


def swap_elden(raw, new, old=None):
    """Elden Ring: not encrypted. 10 character slots + 1 general block, each with an MD5 in front."""
    if raw[:4] != b"BND4" or len(raw) < ER_GENERAL[0] + 16 + ER_GENERAL[1]:
        raise SwapError("this doesn't look like an Elden Ring save (ER0000.sl2)")
    regions = [(0x300 + n * ER_SLOT_STRIDE, ER_SLOT_SIZE) for n in range(10)] + [ER_GENERAL]
    md5_ok = [hashlib.md5(raw[c + 16 : c + 16 + n]).digest() == raw[c : c + 16] for c, n in regions]
    if not any(md5_ok):
        raise SwapError("none of the save's checksums match, so the file isn't what the script expects. Nothing changed.")
    if old is None:
        counts = collections.Counter()
        for c, n in regions:
            block = raw[c + 16 : c + 16 + n]
            for i in range(0, len(block) - 7, 4):
                v = struct.unpack_from("<Q", block, i)[0]
                if steam_range(v):
                    counts[v] += 1
        if not counts:
            raise SwapError("couldn't find a Steam ID inside the save")
        old = counts.most_common(1)[0][0]
    if old == new:
        raise SwapError(f"the save already has Steam ID {new}")
    out = bytearray(raw)
    ob, nb = id_bytes(old), id_bytes(new)
    hits = 0
    for (c, n), ok in zip(regions, md5_ok):
        block = bytes(out[c + 16 : c + 16 + n])
        k = block.count(ob)
        if not k:
            continue
        if not ok:
            raise SwapError("a part of the save that holds the Steam ID has a wrong checksum already. Nothing changed.")
        block = block.replace(ob, nb)
        out[c + 16 : c + 16 + n] = block
        out[c : c + 16] = hashlib.md5(block).digest()
        hits += k
    if not hits:
        raise SwapError(f"Steam ID {old} isn't inside this save")
    return bytes(out), old, hits


def bnd4_entries(raw):
    if raw[:4] != b"BND4":
        raise SwapError("not a BND4 save file")
    count = struct.unpack_from("<i", raw, 12)[0]
    if not 0 < count < 1000:
        raise SwapError("the save's entry list looks wrong")
    out = []
    for i in range(count):
        h = 64 + 32 * i
        if raw[h : h + 8] != b"\x40\x00\x00\x00\xff\xff\xff\xff":
            continue
        size = struct.unpack_from("<i", raw, h + 8)[0]
        off = struct.unpack_from("<i", raw, h + 16)[0]
        if 32 <= size and 0 < off and off + size <= len(raw) and (size - 16) % 16 == 0:
            out.append((i, off, size))
    return out


def nr_checksum_ok(clean):
    return len(clean) > 32 and hashlib.md5(clean[4:-28]).digest() == clean[-28:-12]


def swap_nightreign(raw, new, old=None):
    """Nightreign: each entry is AES-128-CBC (IV = its first 16 bytes) with an MD5 near its end.
    The Steam ID is at offset 8 of entry 10."""
    from souls_crypto import cbc_decrypt, cbc_encrypt

    entries = bnd4_entries(raw)
    clean = {}
    for i, off, size in entries:
        clean[i] = cbc_decrypt(NR_KEY, raw[off : off + 16], raw[off + 16 : off + size])
    ok = {i: nr_checksum_ok(c) for i, c in clean.items()}
    if 10 not in clean or not ok[10]:
        raise SwapError("couldn't read the save's profile part (wrong checksum after decrypting), so the file isn't what the script expects. Nothing changed.")
    found = struct.unpack_from("<Q", clean[10], 8)[0]
    if not steam_range(found):
        raise SwapError("the profile part doesn't hold a Steam ID where expected. Nothing changed.")
    old = old or found
    if old == new:
        raise SwapError(f"the save already has Steam ID {new}")
    ob, nb = id_bytes(old), id_bytes(new)
    out = bytearray(raw)
    hits, changed = 0, []
    for i, off, size in entries:
        c = clean[i]
        k = c[4:-28].count(ob)
        if not k:
            continue
        if not ok[i]:
            raise SwapError(f"entry {i} holds the Steam ID but its checksum is already wrong. Nothing changed.")
        body = c[:4] + c[4:-28].replace(ob, nb)
        c = body + hashlib.md5(body[4:]).digest() + c[-12:]
        iv = raw[off : off + 16]
        enc = cbc_encrypt(NR_KEY, iv, c)
        if len(enc) != size - 16:
            raise SwapError("re-encrypting changed the size. Nothing changed.")
        out[off + 16 : off + size] = enc
        hits += k
        changed.append((i, off, size))
    if not hits:
        raise SwapError(f"Steam ID {old} isn't inside this save")
    # Read the result back the way the game would.
    for i, off, size in changed:
        back = cbc_decrypt(NR_KEY, bytes(out[off : off + 16]), bytes(out[off + 16 : off + size]))
        if not nr_checksum_ok(back) or ob in back[4:-28]:
            raise SwapError("checking the new file failed. Nothing changed.")
    return bytes(out), old, hits


def swap_file(path, new, old=None, out_path=None, keep_copy=True):
    """Changes the Steam ID inside a save. Returns the old ID."""
    name = os.path.basename(path).upper()
    raw = open(path, "rb").read()
    if not any(raw[:4096]):
        raise SwapError("the file is empty (all zeros). It may be broken; try Steam Cloud or a backup.")
    if name.startswith("ER"):
        data, old, hits = swap_elden(raw, new, old)
    elif name.startswith("NR"):
        data, old, hits = swap_nightreign(raw, new, old)
    else:
        raise SwapError("only Elden Ring (ER0000.sl2) and Nightreign (NR0000.sl2) saves are supported for now")
    target = out_path or path
    if keep_copy and target == path:
        keep = f"{path}.before-id-swap_{datetime.datetime.now():%Y-%m-%d_%H-%M-%S}"
        shutil.copy2(path, keep)
        print(f"Kept the original as {keep}")
    tmp = target + ".part"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, target)
    print(f"{os.path.basename(path)}: Steam ID {old} -> {new} ({hits} places), checksums updated: {target}")
    return old


def cmd_swap(path, src, dst, out):
    dst = to64(dst) if dst else active_account()
    if not dst:
        sys.exit("Couldn't tell which Steam account is signed in. Use --to <SteamID64>.")
    try:
        swap_file(path, dst, to64(src) if src else None, out)
    except SwapError as e:
        sys.exit(f"Stopped: {e}")


def main():
    ap = argparse.ArgumentParser(description="Steam IDs and souls game save folders")
    sub = ap.add_subparsers(dest="cmd")
    m = sub.add_parser("move", help="copy a save into another account's folder")
    m.add_argument("game", help="e.g. Nightreign, EldenRing, DarkSoulsIII, Sekiro")
    m.add_argument("--from", dest="src", help="SteamID64 (or account id) the save is under now")
    m.add_argument("--to", dest="dst", help="SteamID64 to move it to (default: signed-in account)")
    m.add_argument("--swap", action="store_true", help="also change the Steam ID inside the save")
    w = sub.add_parser("swap", help="change the Steam ID inside one save file")
    w.add_argument("file", help="ER0000.sl2 or NR0000.sl2")
    w.add_argument("--from", dest="src", help="the ID inside it now (default: read from the file)")
    w.add_argument("--to", dest="dst", help="new SteamID64 (default: signed-in account)")
    w.add_argument("--out", help="write here instead of changing the file")
    a = ap.parse_args()
    if a.cmd == "move":
        cmd_move(a.game, a.src, a.dst, a.swap)
    elif a.cmd == "swap":
        cmd_swap(a.file, a.src, a.dst, a.out)
    else:
        cmd_list()


if __name__ == "__main__":
    main()
