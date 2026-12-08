# `uuid`

RFC 9562 UUID generation (`v4`, time-ordered `v7`), parsing/formatting in canonical hyphenated, raw 32-char hex, binary, and URL-safe Base64 forms, and byte-wise ordering. Pure Mote (`uuid.uuid` re-exported at root `uuid`; imports `random` and `base64`).

```mote,ignore
import uuid.Uuid
let id = Uuid.v4()?
let text = id.to_string()
...
```

## `Uuid` (`uuid.uuid`)

16-byte value `struct` (`Eq`, `Ord`, `Display`) ordered lexicographically by raw bytes (`priv` storage).

### Constructors & Generators

* `Uuid.nil() -> Uuid` — returns all-zero `00000000-0000-0000-0000-000000000000`.
* `Uuid.from_bytes(bytes: [UInt8]) -> Result<Uuid, StdError>` — wraps exact 16-byte slice; returns `Err(InvalidData)` if length != `16`.
* `Uuid.v4() -> Result<Uuid, StdError>` — generates random v4 UUID using OS CSPRNG (`random.system_bytes`).
* `Uuid.v4_from(var random: Random) -> Uuid` — generates deterministic/seeded v4 UUID from `Random`.
* `Uuid.v7(unix_millis: Int) -> Result<Uuid, StdError>` — generates time-ordered v7 UUID from OS RNG; returns `Err(InvalidData)` if `unix_millis` is outside `[0, 2^48)`.
* `Uuid.v7_from(unix_millis: Int, var random: Random) -> Result<Uuid, StdError>` — generates time-ordered v7 UUID using `Random`; returns `Err(InvalidData)` if `unix_millis` is outside `[0, 2^48)`.
* `Uuid.parse(text: String) -> Result<Uuid, StdError>` — parses 36-char hyphenated or 32-char hex UUID (case-insensitive); returns `Err(InvalidData)` on malformed input.
* `Uuid.from_base64(text: String) -> Result<Uuid, StdError>` — parses 22-char unpadded URL-safe Base64 UUID (`Err` on invalid Base64 or wrong decoded byte count).

### Inspection, Formatting & Ordering

* `bytes(self) -> [UInt8]` — returns 16-byte array copy.
* `version(self) -> Int` — extracts 4-bit version nibble (`0..=15`).
* `is_nil(self) -> Bool` — `true` if all `16` bytes are `0`.
* `unix_millis(self) -> Int?` — extracts 48-bit Unix timestamp in milliseconds for `v7`, else `null`.
* `to_base64(self) -> String` — 22-character unpadded URL-safe Base64 encoding.
* `to_simple(self) -> String` — 32 lowercase hexadecimal characters without hyphens.
* `to_string(self) -> String` — canonical lowercase hyphenated `8-4-4-4-12` representation.
* `eq(self, other: Uuid) -> Bool` / `compare(self, other: Uuid) -> Int` (`-1`, `0`, `1`) — unsigned byte equality and lexicographical comparison.
