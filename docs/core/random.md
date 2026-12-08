# `random`

OS cryptographic entropy (`system_bytes`, `system_int`), deterministic `xoshiro256++` pseudo-random generator (`Random`), distributions, shuffling, and array sampling helpers. Backed by native code in `mote_std/random/lib/` (`extern "random"`).

Submodules `random.system`, `random.generator`, and `random.arrays` are re-exported at root `random`.

```mote,ignore
import random.{ Random, system_bytes }
var rng = Random.seeded(42)
let roll = rng.between(1, 7)
...
```

## OS CSPRNG (`random.system`)

#### `system_bytes(count: Int) -> Result<[UInt8], StdError>`
Reads `count` cryptographically random bytes from the OS CSPRNG; returns `Err(Other)` on system entropy failure.
* `count: Int` — number of random bytes requested.

#### `system_int() -> Result<Int, StdError>`
Reads `8` OS CSPRNG bytes as a signed `Int`.

---

## `Random` Generator (`random.generator`)

Non-cryptographic `xoshiro256++` PRNG value `struct` (seeded via `splitmix64`). Every generation method mutates `var self`.

* `Random.seeded(seed: Int) -> Random` — deterministic generator initialized from `seed`.
* `Random.system() -> Result<Random, StdError>` — generator seeded from `system_int()`.
* `next_bits(var self) -> UInt64` — advances state and returns 64 uniform bits.
* `below(var self, limit: Int) -> Int` — unbiased integer in `[0, limit)`; faults if `limit <= 0`.
* `between(var self, low: Int, high: Int) -> Int` — unbiased integer in `[low, high)`; faults if `high <= low`.
* `float(var self) -> Float` — uniform float in `[0.0, 1.0)`.
* `bool(var self) -> Bool` — fair coin flip.
* `bytes(var self, count: Int) -> [UInt8]` — array of `count` PRNG bytes.
* `uniform(var self, low: Float, high: Float) -> Float` — uniform float in `[low, high)`; faults if `high <= low`.
* `normal(var self, mean: Float = 0.0, std: Float = 1.0) -> Float` — Box-Muller Gaussian sample `N(mean, std^2)`; faults if `std < 0.0`.
* `shuffled<T>(var self, items: List<T>) -> List<T>` / `shuffled_array<T>(var self, items: [T]) -> [T]` — Fisher-Yates shuffled copy.
* `shuffle<T>(var self, var items: MutSpan<T>)` — shuffles mutable view elements in place.
* `choose<T>(var self, items: List<T>) -> T?` — random element from `items`, or `null` if empty.
* `choice<T>(var self, items: [T], n: Int) -> [T]` — `n` samples with replacement from `items`; faults if `n < 0` or `n > 0` with empty `items`.
* Bulk PRNG arrays (each faults if `n < 0` or domain bounds are invalid):
  * `rand(var self, n: Int) -> [Float]` — `n` uniform floats in `[0.0, 1.0)`.
  * `uniform_array(var self, n: Int, low: Float, high: Float) -> [Float]` — `n` uniform floats in `[low, high)`.
  * `randn(var self, n: Int) -> [Float]` — `n` standard normal floats.
  * `normal_array(var self, n: Int, mean: Float = 0.0, std: Float = 1.0) -> [Float]` — `n` Gaussian `N(mean, std^2)` floats.
  * `randint(var self, n: Int, low: Int, high: Int) -> [Int]` — `n` uniform integers in `[low, high)`.
  * `randbool(var self, n: Int) -> [Bool]` — `n` fair booleans.
  * `permutation(var self, n: Int) -> [Int]` — random permutation of `0..n`.

---

## Convenience Array Functions (`random.arrays`)

Each function creates `Random.system()?`, delegates to the corresponding `Random` array method, propagates system RNG errors, and faults on invalid `n` or range parameters:

#### `rand(n: Int) -> Result<[Float], StdError>`
Generates `n` uniform floats in `[0.0, 1.0)`.
* `n: Int` — output array length (`>= 0`).

#### `randn(n: Int) -> Result<[Float], StdError>`
Generates `n` standard normal (`N(0, 1)`) floats.
* `n: Int` — output array length (`>= 0`).

#### `uniform(n: Int, low: Float, high: Float) -> Result<[Float], StdError>`
Generates `n` uniform floats in `[low, high)`.
* `n: Int` — output length (`>= 0`).
* `low: Float`, `high: Float` — half-open interval (`high > low`).

#### `normal(n: Int, mean: Float = 0.0, std: Float = 1.0) -> Result<[Float], StdError>`
Generates `n` Gaussian samples from `N(mean, std^2)`.
* `n: Int` — output length (`>= 0`).
* `mean: Float`, `std: Float` — distribution parameters (`std >= 0.0`).

#### `randint(n: Int, low: Int, high: Int) -> Result<[Int], StdError>`
Generates `n` uniform integers in `[low, high)`.
* `n: Int` — output length (`>= 0`).
* `low: Int`, `high: Int` — half-open integer bounds (`high > low`).

#### `randbool(n: Int) -> Result<[Bool], StdError>` / `permutation(n: Int) -> Result<[Int], StdError>`
Generates `n` fair booleans or a random permutation of `0..n`.
* `n: Int` — output length (`>= 0`).
