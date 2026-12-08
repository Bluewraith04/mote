# `compress`

One-shot and streaming compression and decompression for Gzip, Zlib, and raw Deflate formats. Backed by a Rust native crate (`mote_std/compress/rust/`) via `extern "compress"`.

Submodules `compress.buffer` and `compress.stream` are re-exported at root `compress`.

```mote,ignore
import compress.{ Format, compress, decompress }
let packed = compress(Format.Gzip, payload)?
...
```

## Formats & Streaming (`compress.stream`)

### `Format`
Compression container format enum:
* `Gzip` — RFC 1952 gzip header/trailer around deflate stream.
* `Zlib` — RFC 1950 zlib header/trailer around deflate stream.
* `Deflate` — raw RFC 1951 deflate stream.

### `Encoder`
`Closeable` streaming compressor holding a native compressor handle (`priv` handle; wrap in `with` or call `close()`/`finish()`).

#### `Encoder.new(format: Format, level: Int = 6) -> Result<Encoder, StdError>`
Creates a streaming compressor. Returns `Err(InvalidData)` if `level` is outside `0..=9`.
* `format: Format` — output compression format.
* `level: Int` — compression level `0` (store) to `9` (best).

#### `push(self, data: [UInt8]) -> Result<[UInt8], StdError>`
Feeds uncompressed bytes into the compressor and returns any immediately produced compressed bytes. Faults if `self` is closed.
* `data: [UInt8]` — next uncompressed byte chunk.

#### `finish(self) -> Result<[UInt8], StdError>`
Flushes and finalizes the compressed stream, returning remaining bytes. Faults if `self` is already closed.

#### `close(self) -> Result<Null, StdError>`
Releases the native encoder handle; returns `Err(Other)` if called after `close()`.

### `Decoder`
`Closeable` streaming decompressor with optional output-size cap (`priv` handle).

#### `Decoder.new(format: Format, limit: Int = -1) -> Decoder`
Creates a streaming decompressor.
* `format: Format` — input compression format.
* `limit: Int` — maximum decompressed byte count (`-1` for unlimited).

#### `push(self, data: [UInt8]) -> Result<[UInt8], StdError>`
Decompresses an input chunk and returns available output bytes. Faults if `self` is closed; returns `Err(InvalidData)` on corrupt input, trailing stream bytes, or exceeding `limit`.
* `data: [UInt8]` — next compressed byte chunk.

#### `finish(self) -> Result<[UInt8], StdError>`
Finalizes decompression and returns remaining output bytes. Faults if `self` is closed; returns `Err(InvalidData)` if the compressed stream is truncated.

#### `close(self) -> Result<Null, StdError>`
Releases the native decoder handle; returns `Err(Other)` on second close.

---

## Whole-Buffer Functions (`compress.buffer`)

#### `compress(format: Format, data: [UInt8], level: Int = 6) -> Result<[UInt8], StdError>`
Compresses an entire byte array using a managed `Encoder`.
* `format: Format` — compression format.
* `data: [UInt8]` — uncompressed bytes.
* `level: Int` — compression level (`0..=9`).

#### `decompress(format: Format, data: [UInt8], limit: Int = -1) -> Result<[UInt8], StdError>`
Decompresses an entire byte array, enforcing `limit` and closing its internal `Decoder` on both success and failure.
* `format: Format` — compression format.
* `data: [UInt8]` — compressed bytes.
* `limit: Int` — maximum allowed output bytes (`-1` for unlimited).
