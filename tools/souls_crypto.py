"""AES-128-CBC without padding, for FromSoftware save files.
Uses the `cryptography` package when it's installed (fast), otherwise this pure-Python AES
(slower, about half a minute for a big save, but needs nothing installed)."""

import struct

try:
    from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes

    def cbc_decrypt(key, iv, data):
        d = Cipher(algorithms.AES(key), modes.CBC(iv)).decryptor()
        return d.update(data) + d.finalize()

    def cbc_encrypt(key, iv, data):
        e = Cipher(algorithms.AES(key), modes.CBC(iv)).encryptor()
        return e.update(data) + e.finalize()

    BACKEND = "cryptography"
except ImportError:
    BACKEND = "built-in"


# ---------------------------------------------------------------- pure-Python AES-128


def _mul(a, b):
    r = 0
    while b:
        if b & 1:
            r ^= a
        a <<= 1
        if a & 0x100:
            a ^= 0x11B
        b >>= 1
    return r


def _make_tables():
    sbox = [0] * 256
    inv = [0] * 256
    for x in range(256):
        # multiplicative inverse in GF(2^8), then the affine transform
        y = 0 if x == 0 else next(v for v in range(1, 256) if _mul(x, v) == 1)
        s = y
        for i in range(1, 5):
            s ^= ((y << i) | (y >> (8 - i))) & 0xFF
        s ^= 0x63
        sbox[x] = s
        inv[s] = x
    ror = lambda w: ((w >> 8) | (w << 24)) & 0xFFFFFFFF
    te0 = [(_mul(s, 2) << 24) | (s << 16) | (s << 8) | _mul(s, 3) for s in sbox]
    td0 = [(_mul(s, 14) << 24) | (_mul(s, 9) << 16) | (_mul(s, 13) << 8) | _mul(s, 11) for s in inv]
    te = [te0]
    td = [td0]
    for _ in range(3):
        te.append([ror(w) for w in te[-1]])
        td.append([ror(w) for w in td[-1]])
    return sbox, inv, te, td


_S, _SI, (_TE0, _TE1, _TE2, _TE3), (_TD0, _TD1, _TD2, _TD3) = _make_tables()


def _expand(key):
    w = list(struct.unpack(">4I", key))
    rcon = 1
    for i in range(4, 44):
        t = w[i - 1]
        if i % 4 == 0:
            t = ((t << 8) | (t >> 24)) & 0xFFFFFFFF
            t = (_S[t >> 24] << 24) | (_S[(t >> 16) & 255] << 16) | (_S[(t >> 8) & 255] << 8) | _S[t & 255]
            t ^= rcon << 24
            rcon = _mul(rcon, 2)
        w.append(w[i - 4] ^ t)
    return w


def _inv_mix(w):
    return _TD0[_S[w >> 24]] ^ _TD1[_S[(w >> 16) & 255]] ^ _TD2[_S[(w >> 8) & 255]] ^ _TD3[_S[w & 255]]


def _dec_keys(rk):
    dk = rk[40:44]
    for r in range(9, 0, -1):
        dk += [_inv_mix(x) for x in rk[4 * r : 4 * r + 4]]
    return dk + rk[0:4]


def _enc_block(rk, s0, s1, s2, s3):
    s0 ^= rk[0]; s1 ^= rk[1]; s2 ^= rk[2]; s3 ^= rk[3]
    for r in range(1, 10):
        k = 4 * r
        t0 = _TE0[s0 >> 24] ^ _TE1[(s1 >> 16) & 255] ^ _TE2[(s2 >> 8) & 255] ^ _TE3[s3 & 255] ^ rk[k]
        t1 = _TE0[s1 >> 24] ^ _TE1[(s2 >> 16) & 255] ^ _TE2[(s3 >> 8) & 255] ^ _TE3[s0 & 255] ^ rk[k + 1]
        t2 = _TE0[s2 >> 24] ^ _TE1[(s3 >> 16) & 255] ^ _TE2[(s0 >> 8) & 255] ^ _TE3[s1 & 255] ^ rk[k + 2]
        t3 = _TE0[s3 >> 24] ^ _TE1[(s0 >> 16) & 255] ^ _TE2[(s1 >> 8) & 255] ^ _TE3[s2 & 255] ^ rk[k + 3]
        s0, s1, s2, s3 = t0, t1, t2, t3
    S = _S
    return (
        ((S[s0 >> 24] << 24) | (S[(s1 >> 16) & 255] << 16) | (S[(s2 >> 8) & 255] << 8) | S[s3 & 255]) ^ rk[40],
        ((S[s1 >> 24] << 24) | (S[(s2 >> 16) & 255] << 16) | (S[(s3 >> 8) & 255] << 8) | S[s0 & 255]) ^ rk[41],
        ((S[s2 >> 24] << 24) | (S[(s3 >> 16) & 255] << 16) | (S[(s0 >> 8) & 255] << 8) | S[s1 & 255]) ^ rk[42],
        ((S[s3 >> 24] << 24) | (S[(s0 >> 16) & 255] << 16) | (S[(s1 >> 8) & 255] << 8) | S[s2 & 255]) ^ rk[43],
    )


def _dec_block(dk, s0, s1, s2, s3):
    s0 ^= dk[0]; s1 ^= dk[1]; s2 ^= dk[2]; s3 ^= dk[3]
    for r in range(1, 10):
        k = 4 * r
        t0 = _TD0[s0 >> 24] ^ _TD1[(s3 >> 16) & 255] ^ _TD2[(s2 >> 8) & 255] ^ _TD3[s1 & 255] ^ dk[k]
        t1 = _TD0[s1 >> 24] ^ _TD1[(s0 >> 16) & 255] ^ _TD2[(s3 >> 8) & 255] ^ _TD3[s2 & 255] ^ dk[k + 1]
        t2 = _TD0[s2 >> 24] ^ _TD1[(s1 >> 16) & 255] ^ _TD2[(s0 >> 8) & 255] ^ _TD3[s3 & 255] ^ dk[k + 2]
        t3 = _TD0[s3 >> 24] ^ _TD1[(s2 >> 16) & 255] ^ _TD2[(s1 >> 8) & 255] ^ _TD3[s0 & 255] ^ dk[k + 3]
        s0, s1, s2, s3 = t0, t1, t2, t3
    S = _SI
    return (
        ((S[s0 >> 24] << 24) | (S[(s3 >> 16) & 255] << 16) | (S[(s2 >> 8) & 255] << 8) | S[s1 & 255]) ^ dk[40],
        ((S[s1 >> 24] << 24) | (S[(s0 >> 16) & 255] << 16) | (S[(s3 >> 8) & 255] << 8) | S[s2 & 255]) ^ dk[41],
        ((S[s2 >> 24] << 24) | (S[(s1 >> 16) & 255] << 16) | (S[(s0 >> 8) & 255] << 8) | S[s3 & 255]) ^ dk[42],
        ((S[s3 >> 24] << 24) | (S[(s2 >> 16) & 255] << 16) | (S[(s1 >> 8) & 255] << 8) | S[s0 & 255]) ^ dk[43],
    )


def py_cbc_decrypt(key, iv, data):
    if len(data) % 16:
        raise ValueError("encrypted data isn't a whole number of AES blocks")
    dk = _dec_keys(_expand(key))
    words = struct.unpack(f">{len(data) // 4}I", data)
    p0, p1, p2, p3 = struct.unpack(">4I", iv)
    out = []
    for i in range(0, len(words), 4):
        c0, c1, c2, c3 = words[i : i + 4]
        d0, d1, d2, d3 = _dec_block(dk, c0, c1, c2, c3)
        out += (d0 ^ p0, d1 ^ p1, d2 ^ p2, d3 ^ p3)
        p0, p1, p2, p3 = c0, c1, c2, c3
    return struct.pack(f">{len(out)}I", *out)


def py_cbc_encrypt(key, iv, data):
    if len(data) % 16:
        raise ValueError("data isn't a whole number of AES blocks")
    rk = _expand(key)
    words = struct.unpack(f">{len(data) // 4}I", data)
    c0, c1, c2, c3 = struct.unpack(">4I", iv)
    out = []
    for i in range(0, len(words), 4):
        c0, c1, c2, c3 = _enc_block(rk, words[i] ^ c0, words[i + 1] ^ c1, words[i + 2] ^ c2, words[i + 3] ^ c3)
        out += (c0, c1, c2, c3)
    return struct.pack(f">{len(out)}I", *out)


if BACKEND == "built-in":
    cbc_decrypt, cbc_encrypt = py_cbc_decrypt, py_cbc_encrypt


def self_test():
    """NIST SP 800-38A F.2.1 (AES-128-CBC), first two blocks."""
    key = bytes.fromhex("2b7e151628aed2a6abf7158809cf4f3c")
    iv = bytes.fromhex("000102030405060708090a0b0c0d0e0f")
    pt = bytes.fromhex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51")
    ct = bytes.fromhex("7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2")
    assert py_cbc_encrypt(key, iv, pt) == ct, "AES encrypt self-test failed"
    assert py_cbc_decrypt(key, iv, ct) == pt, "AES decrypt self-test failed"
    assert cbc_decrypt(key, iv, ct) == pt and cbc_encrypt(key, iv, pt) == ct


if __name__ == "__main__":
    self_test()
    print("AES self-test passed, backend:", BACKEND)
