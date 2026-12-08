# `crypto`

SHA-2 hashing (one-shot and streaming), HMAC, HKDF, constant-time byte comparison, and hex encoding/decoding. Backed by a Rust native crate (`mote_std/crypto/rust/`) via `extern "crypto"`.

Submodules `crypto.hash` and `crypto.hex` are re-exported at root `crypto`.

```mote,ignore
import crypto.{ Algorithm, hash_text, hmac }
let tag = hmac(Algorithm.Sha256, secret, msg).to_hex()
...
```

## Types (`crypto.hash`)

### `Algorithm`
Supported SHA-2 hash algorithm enum:
* `Sha256` — 256-bit (32-byte) digest.
* `Sha384` — 384-bit (48-byte) digest.
* `Sha512` — 512-bit (64-byte) digest.

#### `size(self) -> Int`
Returns digest length in bytes (`32`, `48`, or `64`).

### `Digest`
Value `struct` (`Eq`, `Display`) storing an inline 64-byte digest buffer with constant-time equality (`__eq__` / `eq` delegate to constant-time comparison).

#### `len(self) -> Int`
Returns active digest byte length (`32`, `48`, or `64`).

#### `bytes(self) -> [UInt8]`
Returns a freshly allocated `[UInt8]` copy of the digest bytes.

#### `to_hex(self) -> String` / `to_string(self) -> String`
Returns lowercase hexadecimal representation of the digest.

#### `eq(self, other: Digest) -> Bool` / `__eq__(self, other: Digest) -> Bool`
Compares digests in constant time via `equal`.
* `other: Digest` — digest to compare against.

### `Hasher`
`Closeable` streaming SHA-2 hasher (`priv` handle). Always finish via `finish()` or release via `close()` / `with`.

#### `Hasher.new(algorithm: Algorithm) -> Hasher`
Allocates a streaming hasher for `algorithm`.
* `algorithm: Algorithm` — SHA-2 variant.

#### `update(self, data: [UInt8])`
Feeds bytes into the hash state; faults if already finished or closed.
* `data: [UInt8]` — input byte chunk.

#### `update_text(self, text: String)`
Feeds the UTF-8 bytes of `text` into the hash state; faults if finished or closed.
* `text: String` — input string.

#### `finish(self) -> Digest`
Consumes the native state and returns the computed `Digest`; faults if already finished or closed.

#### `close(self) -> Result<Null, StdError>`
Idempotent cleanup; frees an unfinished hasher and returns `Ok(null)` if already finished or closed (safe with `with`).

---

## Hashing, MAC, KDF & Hex Functions

#### `hash(algorithm: Algorithm, data: [UInt8]) -> Digest`
Computes one-shot SHA-2 digest of `data` (`crypto.hash`).
* `algorithm: Algorithm` — hash function.
* `data: [UInt8]` — input bytes.

#### `hash_text(algorithm: Algorithm, text: String) -> Digest`
Computes one-shot SHA-2 digest of `text`'s UTF-8 bytes (`crypto.hash`).
* `algorithm: Algorithm` — hash function.
* `text: String` — input string.

#### `hmac(algorithm: Algorithm, key: [UInt8], data: [UInt8]) -> Digest`
Computes HMAC digest of `data` keyed with `key` (`crypto.hash`).
* `algorithm: Algorithm` — underlying hash algorithm.
* `key: [UInt8]` — MAC secret key bytes.
* `data: [UInt8]` — message bytes.

#### `hkdf(algorithm: Algorithm, secret: [UInt8], salt: [UInt8], info: [UInt8], length: Int) -> Result<[UInt8], StdError>`
Derives `length` key bytes via RFC 5869 HKDF (`crypto.hash`; empty `salt` uses a zero salt). Returns `Err(InvalidData)` if `length < 0` or `length > 255 * algorithm.size()`.
* `algorithm: Algorithm` — hash algorithm for extract/expand.
* `secret: [UInt8]` — input keying material.
* `salt: [UInt8]` — optional salt bytes (empty for all-zero).
* `info: [UInt8]` — context/application info bytes.
* `length: Int` — requested output byte count.

#### `equal(a: [UInt8], b: [UInt8]) -> Bool`
Constant-time equality check over byte arrays (`crypto.hash`); timing depends only on slice lengths.
* `a: [UInt8]` — first byte array.
* `b: [UInt8]` — second byte array.

#### `to_hex(bytes: [UInt8]) -> String`
Encodes `bytes` as lowercase hex characters (`crypto.hex`).
* `bytes: [UInt8]` — input bytes.

#### `from_hex(text: String) -> Result<[UInt8], StdError>`
Decodes uppercase or lowercase hex text to bytes (`crypto.hex`). Returns `Err(InvalidData)` on odd length or non-hex digits.
* `text: String` — hexadecimal input text.
