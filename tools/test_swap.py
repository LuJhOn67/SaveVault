"""Tests the Steam ID swap on fake Elden Ring and Nightreign saves (made here, deleted after).
Run: python test_swap.py"""
import os, sys, struct, hashlib, shutil, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import souls_steamid as s
from souls_crypto import cbc_encrypt, cbc_decrypt
import tempfile
W = tempfile.mkdtemp(prefix='souls-test-')
OLD, NEW = 76561198000000001, 76561198000000002
ob, nb = struct.pack('<Q', OLD), struct.pack('<Q', NEW)

def nr_clean(n, with_id):
    body = bytearray(os.urandom(n))
    if with_id:
        for p in (8, 1000, n - 200):
            body[p:p+8] = ob
    body[-28:-12] = hashlib.md5(bytes(body[4:-28])).digest()
    return bytes(body)

def make_nr(path, bad_checksum=False):
    cnt = 12
    sizes = [0x10000 + 16] * cnt
    hdr = bytearray(64); hdr[:4] = b'BND4'; struct.pack_into('<i', hdr, 12, cnt)
    ents = bytearray(); data = bytearray(); off = 64 + 32 * cnt
    cleans = []
    for i in range(cnt):
        c = nr_clean(sizes[i] - 16, i in (0, 3, 10))
        if bad_checksum and i == 3:
            c = c[:20] + b'X' + c[21:]
        cleans.append(c)
        iv = os.urandom(16)
        blob = iv + cbc_encrypt(s.NR_KEY, iv, c)
        e = bytearray(32); e[:8] = b'\x40\x00\x00\x00\xff\xff\xff\xff'
        struct.pack_into('<i', e, 8, len(blob)); struct.pack_into('<i', e, 16, off + len(data))
        ents += e; data += blob
    open(path, 'wb').write(bytes(hdr + ents + data))

def check_nr(path):
    raw = open(path, 'rb').read()
    for i, off, size in s.bnd4_entries(raw):
        c = cbc_decrypt(s.NR_KEY, raw[off:off+16], raw[off+16:off+size])
        assert s.nr_checksum_ok(c), f'entry {i} checksum bad'
        assert ob not in c, f'old id left in entry {i}'
        if i in (0, 3, 10):
            assert c.count(nb) == 3, f'entry {i} new id count {c.count(nb)}'
    print('  OK: checksums valid, old ID gone, new ID in all 9 places')

def make_er(path):
    raw = bytearray(0x01901BB0); raw[:4] = b'BND4'
    regions = [(0x300 + n * s.ER_SLOT_STRIDE, s.ER_SLOT_SIZE) for n in range(10)] + [s.ER_GENERAL]
    for k, (c, n) in enumerate(regions):
        if k in (0, 10):
            raw[c+16:c+16+n] = os.urandom(n)
            for p in (16, 4000, n - 64):
                raw[c+16+p:c+16+p+8] = ob
        raw[c:c+16] = hashlib.md5(bytes(raw[c+16:c+16+n])).digest()
    open(path, 'wb').write(raw)

def check_er(path):
    raw = open(path, 'rb').read()
    regions = [(0x300 + n * s.ER_SLOT_STRIDE, s.ER_SLOT_SIZE) for n in range(10)] + [s.ER_GENERAL]
    for c, n in regions:
        assert hashlib.md5(raw[c+16:c+16+n]).digest() == raw[c:c+16]
    assert ob not in raw and raw.count(nb) == 6
    print('  OK: all 11 checksums valid, old ID gone, new ID in all 6 places')

print('Nightreign fake save:'); p = os.path.join(W, 'NR0000.sl2'); make_nr(p)
s.swap_file(p, NEW); check_nr(p)
print('Nightreign with an already broken part (must refuse):'); make_nr(p, bad_checksum=True)
before = open(p, 'rb').read()
try: s.swap_file(p, NEW); print('  FAIL: no refusal')
except s.SwapError as e: print('  refused:', e); assert open(p, 'rb').read() == before
print('Elden Ring fake save:'); p = os.path.join(W, 'ER0000.sl2'); make_er(p)
s.swap_file(p, NEW); check_er(p)
print('All tests passed.')
shutil.rmtree(W, ignore_errors=True)
