# `sqlite`

SQLite database connections, parameterized queries, prepared statements, streaming rows, transactions, and reflection decoding into structs/classes. Backed by a Rust native crate (`mote_std/sqlite/rust/`) via `extern "sqlite"`.

Submodules `sqlite.value` and `sqlite.database` plus `Row` are re-exported at root `sqlite`.

```mote,ignore
import sqlite.Database
with db = Database.memory()? {
    db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)")?
    ...
}
```

## Values & Rows (`sqlite.value`, `Row`)

### `SqlValue` & `Value`
* `type SqlValue = Value | Int | Float | String | [UInt8] | Bool | Null` — bindable SQL parameter union.
* `Value` enum: `Null`, `Integer(Int)`, `Real(Float)`, `Text(String)`, `Blob([UInt8])`.
  * `is_null(self) -> Bool`, `as_int(self) -> Int?`, `as_float(self) -> Float?` (also widens `Integer`), `as_text(self) -> String?`, `as_blob(self) -> [UInt8]?`.

#### `to_value(param: SqlValue) -> Value`
Normalizes a `SqlValue` into a `Value` (`Bool` converts to `Integer(1)` or `Integer(0)`; `Null` converts to `Value.Null`).
* `param: SqlValue` — parameter value to normalize.

### `Row`
Query result row class (available at root `sqlite.Row`, `priv` fields).
* `len(self) -> Int` — number of columns.
* `columns(self) -> List<String>` — column names in query order.
* `get(self, index: Int) -> Value` — value at 0-based column `index`; faults if out of bounds.
* `named(self, name: String) -> Value?` — first column matching `name`, or `null`.
* `__getitem__(self, key: Int | String) -> Value?` — column lookup by `Int` index or `String` name (`null` if out of bounds/missing).
* `decode<T>(self) -> Result<T, StdError>` — decodes columns into struct/class `T` matching field names (exact match, then case-insensitive fallback); returns `Err(InvalidData)` on non-struct/class, missing/null non-optional field, type/range mismatch, or unsupported field type.

---

## Databases, Statements & Transactions (`sqlite.database`)

### `TransactionMode`
Lock acquisition mode enum for `begin_transaction`: `Deferred`, `Immediate`, `Exclusive`.

### `Database`
`Closeable` SQLite connection (`priv` handle; every query/execute/transaction method faults if closed).

* `Database.open(path: String) -> Result<Database, StdError>` — opens/creates database at `path` (or `":memory:"`); `Err(Other)` on SQLite error.
* `Database.memory() -> Result<Database, StdError>` — opens a private `":memory:"` database.
* `execute_batch(self, sql: String) -> Result<Null, StdError>` — runs semicolon-separated SQL statements without parameters.
* `execute(self, sql: String, params: List<SqlValue> = []) -> Result<Int, StdError>` — runs one SQL statement with positional `?` bindings and returns changed row count.
* `prepare(self, sql: String) -> Result<PreparedStatement, StdError>` — compiles a reusable `PreparedStatement`.
* `query(self, sql: String, params: List<SqlValue> = []) -> Result<List<Row>, StdError>` / `query_row(...) -> Result<Row?, StdError>` — fetches all rows or first row (`null` if empty).
* `stream(self, sql: String, params: List<SqlValue> = []) -> Result<Stream<Row>, StdError>` — lazily streams rows from `sql`.
* `query_as<T>(self, sql: String, params: List<SqlValue> = []) -> Result<List<T>, StdError>` / `query_row_as<T>(...) -> Result<T?, StdError>` — queries and decodes rows into `T`.
* `stream_as<T>(self, sql: String, params: List<SqlValue> = []) -> Result<Stream<T>, StdError>` — streams decoded `T` values (rows failing decode are skipped).
* `last_insert_id(self) -> Int` — returns last inserted rowid.
* `begin(self) -> Result<Null, StdError>`, `commit(self) -> Result<Null, StdError>`, `rollback(self) -> Result<Null, StdError>` — manual transaction control.
* `transaction<T>(self, body: fn(Database) -> Result<T, StdError>) -> Result<T, StdError>` — starts transaction, commits if `body` returns `Ok`, or rolls back if `body` returns `Err`.
* `begin_transaction(self, mode: TransactionMode = TransactionMode.Deferred) -> Result<Transaction, StdError>` — starts transaction in `mode` and returns a `Closeable` `Transaction`.
* `interrupt(self)` — thread-safely interrupts any active query on `self` (no-op if closed).
* `close(self) -> Result<Null, StdError>` — closes connection; returns `Err(Other)` on second close.

### `PreparedStatement`
`Closeable` compiled statement (`PreparedStatement.new(handle: Int)` wraps a native handle; methods fault if closed).
* `execute(self, params: List<SqlValue> = []) -> Result<Int, StdError>` — runs statement and returns affected row count.
* `execute_batch_params(self, param_rows: List<List<SqlValue>>) -> Result<Int, StdError>` — runs statement across multiple parameter rows in one native call and returns total changes.
* `query(self, params: List<SqlValue> = []) -> Result<List<Row>, StdError>`, `query_row(...) -> Result<Row?, StdError>`, `stream(...) -> Stream<Row>` (empty on bind failure).
* `query_as<T>(...) -> Result<List<T>, StdError>`, `query_row_as<T>(...) -> Result<T?, StdError>`, `stream_as<T>(...) -> Stream<T>` (skips rows failing decode).
* `close(self) -> Result<Null, StdError>` — finalizes statement; returns `Err(Other)` on second close.

### `Transaction`
`Closeable` scoped transaction handle (`Transaction.new(db: Database)`). Uncommitted transactions roll back automatically on `close()`. Methods fault if already committed, rolled back, or closed.
* `execute(self, sql: String, params: List<SqlValue> = []) -> Result<Int, StdError>`, `prepare(self, sql: String) -> Result<PreparedStatement, StdError>`.
* `query(...)`, `query_row(...)`, `stream(...)`, `query_as<T>(...)`, `query_row_as<T>(...)`, `stream_as<T>(...)`.
* `commit(self) -> Result<Null, StdError>` / `rollback(self) -> Result<Null, StdError>` / `close(self) -> Result<Null, StdError>` — finalizes transaction once (subsequent calls are idempotent).
