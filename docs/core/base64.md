# `base64`

Base64 encoding and decoding in standard (`+`/`/`) and URL-safe (`-`/`_`) alphabets. Pure Mote (`base64.codec` and `Alphabet` re-exported at root `base64`).

```mote,ignore
import base64.{ Alphabet, encode, decode_string }
let token = encode(raw, Alphabet.UrlSafe, padded: false)
...
```

## Types

### `Alphabet`
Enum selecting the Base64 character set:
* `Standard` — RFC 4648 standard alphabet (`+` and `/`).
* `UrlSafe` — RFC 4648 URL/filename-safe alphabet (`-` and `_`).

---

## Codec Functions (`base64.codec`)

#### `encode(bytes: [UInt8], alphabet: Alphabet = Alphabet.Standard, padded: Bool = true) -> String`
Encodes `bytes` to a Base64 string.
* `bytes: [UInt8]` — input byte array.
* `alphabet: Alphabet` — character set (`Standard` or `UrlSafe`).
* `padded: Bool` — appends trailing `=` padding when `true`.

#### `encode_string(text: String, alphabet: Alphabet = Alphabet.Standard, padded: Bool = true) -> String`
Encodes the UTF-8 bytes of `text` to a Base64 string.
* `text: String` — UTF-8 input string.
* `alphabet: Alphabet` — character set.
* `padded: Bool` — appends trailing `=` padding when `true`.

#### `decode(text: String, alphabet: Alphabet = Alphabet.Standard) -> Result<[UInt8], StdError>`
Decodes Base64 text (accepting omitted trailing `=`). Returns `Err(InvalidData)` on misplaced padding, invalid length modulo 4, or illegal characters.
* `text: String` — Base64-encoded text.
* `alphabet: Alphabet` — expected character set.

#### `decode_string(text: String, alphabet: Alphabet = Alphabet.Standard) -> Result<String, StdError>`
Decodes Base64 text into a UTF-8 string. Returns `Err(InvalidData)` on invalid Base64 or non-UTF-8 output bytes.
* `text: String` — Base64-encoded text.
* `alphabet: Alphabet` — expected character set.
