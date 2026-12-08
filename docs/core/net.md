# `net`

TCP/UDP sockets, rustls TLS 1.2/1.3 streams and acceptors, RFC 6455 WebSockets, and HTTP/1.1 client/server. Combines `@blocking` sockets (`mote_std/net/lib/`, `extern "net"`) with a Rust TLS crate (`mote_std/net/rust/`, `extern "nettls"`) and imports `base64`, `json`, and `random`.

The `net` root exports **only** submodule aliases (`net.socket`, `net.tls`, `net.http`, `net.websocket`); import items from those submodules rather than directly from `net`.

```mote,ignore
import net.http.{ get, Options }
let res = get("https://example.com", Options(timeout_ms: 5000))?
...
```

## Sockets (`net.socket`)

### `TcpStream`
`Closeable` connected TCP socket (`priv` fd; closes explicitly or via `with`).

* `TcpStream.connect(host: String, port: Int) -> Result<TcpStream, StdError>` — connects without timeout.
* `TcpStream.connect_within(host: String, port: Int, timeout_ms: Int) -> Result<TcpStream, StdError>` — connects with per-address timeout (`< 0` waits indefinitely; `Err(TimedOut | NotFound | ...)` on failure).
* `TcpStream.from_fd(fd: Int) -> TcpStream` — takes ownership of an existing socket fd.
* `descriptor(self) -> Int` — underlying descriptor or `-1` if closed.
* `set_timeout(self, ms: Int)` — sets read/write timeout in ms (`< 0` waits indefinitely).
* `read_into(self, buffer: [UInt8]) -> Result<Int, StdError>` — reads up to `buffer.len()` bytes (`0` at EOF).
* `read(self, count: Int) -> Result<[UInt8], StdError>` — reads up to `count` bytes (empty at EOF).
* `read_all(self) -> Result<[UInt8], StdError>` — reads until peer closes.
* `write(self, bytes: [UInt8]) -> Result<Null, StdError>` / `write_string(self, text: String) -> Result<Null, StdError>` — writes all payload bytes.
* `shutdown_write(self) -> Result<Null, StdError>` — shuts down write half while keeping reads open.
* `peer_addr(self) -> Result<String, StdError>` / `local_addr(self) -> Result<String, StdError>` — formatted `ip:port` (IPv6 bracketed).
* `close(self) -> Result<Null, StdError>` — atomically closes fd; returns `Err(Other)` on second close.

### `TcpListener`
`Closeable` TCP listening socket (`priv` fd).

* `TcpListener.bind(host: String, port: Int) -> Result<TcpListener, StdError>` — binds and listens (backlog `128`; `port == 0` picks an ephemeral port; `""` host binds all interfaces).
* `port(self) -> Result<Int, StdError>` — returns local bound port number.
* `set_timeout(self, ms: Int)` — sets `accept` timeout in ms (`< 0` waits indefinitely).
* `accept(self) -> Result<TcpStream, StdError>` — accepts one connection; returns `Err(TimedOut)` on timeout.
* `close(self) -> Result<Null, StdError>` — atomically closes fd; returns `Err(Other)` on second close.

### `Datagram(size: Int, sender: String)`
Value `struct` describing a received UDP packet.
* `size: Int` — byte length copied into caller buffer.
* `sender: String` — sender `ip:port` address.

### `UdpSocket`
`Closeable` UDP datagram socket (`priv` fd).

* `UdpSocket.bind(host: String, port: Int) -> Result<UdpSocket, StdError>` — binds socket (`port == 0` chooses ephemeral port).
* `port(self) -> Result<Int, StdError>` — local bound port.
* `set_timeout(self, ms: Int)` — sets `recv_from` timeout in ms.
* `send_to(self, host: String, port: Int, bytes: [UInt8]) -> Result<Int, StdError>` — sends datagram and returns bytes written.
* `recv_from(self, buffer: [UInt8]) -> Result<Datagram, StdError>` — receives datagram into `buffer` (truncates oversize packets).
* `close(self) -> Result<Null, StdError>` — atomically closes fd; returns `Err(Other)` on second close.

---

## TLS (`net.tls`)

### `TlsAcceptor`
Validated server PEM certificate chain and private key (`priv` handle).

#### `TlsAcceptor.new(chain: String, key: String) -> Result<TlsAcceptor, StdError>`
Parses PEM certificate chain and key; returns `Err(InvalidData)` if invalid.
* `chain: String` — PEM-encoded certificate chain.
* `key: String` — PEM-encoded private key.

#### `accept(self, tcp: TcpStream) -> Result<TlsStream, StdError>`
Completes server TLS 1.2/1.3 handshake over `tcp` (closes `tcp` on error).
* `tcp: TcpStream` — accepted TCP stream.

### `TlsStream`
`Closeable` single-task TLS stream over `TcpStream` (`priv` fields).

* `TlsStream.connect(host: String, port: Int) -> Result<TlsStream, StdError>` — connects TCP and performs client TLS handshake trusting bundled roots.
* `TlsStream.connect_trusting(host: String, port: Int, roots: String) -> Result<TlsStream, StdError>` — connects trusting bundled roots plus extra PEM `roots`.
* `TlsStream.client(tcp: TcpStream, host: String, roots: String) -> Result<TlsStream, StdError>` — completes client handshake over `tcp` validating `host`; closes `tcp` on failure.
* `set_timeout(self, ms: Int)` — sets underlying TCP socket timeout in ms.
* `read_into(self, buffer: [UInt8]) -> Result<Int, StdError>` — reads decrypted bytes (`0` at EOF/unclean peer close); `Err(Other)` if closed, `Err(InvalidData)` on TLS error.
* `read(self, count: Int) -> Result<[UInt8], StdError>`, `read_all(self) -> Result<[UInt8], StdError>` — reads decrypted bytes.
* `write(self, bytes: [UInt8]) -> Result<Null, StdError>`, `write_string(self, text: String) -> Result<Null, StdError>` — encrypts and writes all bytes (`Err(Other)` if closed).
* `peer_addr(self) -> Result<String, StdError>`, `local_addr(self) -> Result<String, StdError>` — peer/local `ip:port`.
* `close(self) -> Result<Null, StdError>` — sends `close_notify`, frees session, shuts down write, and closes TCP (`Err(Other)` on second close).

---

## WebSockets (`net.websocket`)

### `Message`
WebSocket message payload enum:
* `Text(String)` — UTF-8 text message.
* `Binary([UInt8])` — binary byte message.

### `WebSocket`
RFC 6455 endpoint for single-task use at a time (does not implement `Closeable`; obtain via `net.http.connect_websocket` or `Server.with_sockets`).

* `WebSocket.new(reader: Reader, client: Bool) -> WebSocket` — constructs over internal wire after handshake (`client` enables frame masking).
* `set_timeout(self, ms: Int)` — sets I/O timeout in ms on underlying wire.
* `send_text(var self, text: String) -> Result<Null, StdError>` — sends UTF-8 text frame.
* `send_binary(var self, bytes: [UInt8]) -> Result<Null, StdError>` — sends binary frame.
* `ping(var self, bytes: [UInt8]) -> Result<Null, StdError>` — sends ping frame (max `125` bytes).
* `close(var self, code: Int, reason: String) -> Result<Null, StdError>` — sends close frame (unless already closing) and closes underlying wire.
* `recv(var self) -> Result<Message?, StdError>` — receives next reassembled message (max `16` MiB), auto-answering pings and skipping pongs. Returns `Ok(null)` on peer close (echoing close and closing wire), or closes with an error frame and returns `Err(InvalidData)` on protocol/size/UTF-8 error.

---

## HTTP (`net.http`)

Submodules `net.http.url`, `net.http.message`, `net.http.client`, and `net.http.server` are all re-exported at `net.http`.

### URLs (`net.http.url`)

### `Url(secure: Bool, host: String, port: Int, target: String)`
Value `struct` holding parsed HTTP/WebSocket URL parts.
* `secure: Bool` — `true` for `https` or `wss`.
* `host: String` — host name or IP (IPv6 brackets stripped).
* `port: Int` — port number (defaults to `80` or `443`).
* `target: String` — path and `?query` with fragment removed (defaults to `"/"`).

#### `parse_url(text: String) -> Result<Url, StdError>`
Parses an `http`, `https`, `ws`, or `wss` URL; returns `Err(InvalidData)` on missing/unsupported scheme, empty host, unclosed `[`, or invalid port.
* `text: String` — URL string.

#### `url_encode(text: String) -> String` / `url_decode(text: String) -> String`
Percent-encodes bytes outside RFC 3986 unreserved characters (`A-Za-z0-9-._~`) or decodes `%XX` escapes (leaving invalid escapes or non-UTF-8 unchanged).
* `text: String` — text component to encode or decode.

### Headers, Requests & Responses (`net.http.message`)

### `Headers`
Immutable case-insensitive HTTP header collection (`priv` list; header names stored lowercase).
* `Headers.empty() -> Headers` — empty header list.
* `Headers.from(pairs: [(String, String)]) -> Headers` — builds from `(name, value)` pairs, lowercasing names.
* `len(self) -> Int`, `at(self, index: Int) -> (String, String)`, `pairs(self) -> [(String, String)]`, `clone(self) -> Headers`
* `with_header(self, name: String, value: String) -> Headers` — returns copy appending header.
* `set(self, name: String, value: String) -> Headers` — returns copy replacing first case-insensitive match or appending.
* `__getitem__(self, name: String) -> String?` — case-insensitive lookup of first matching value (`hdrs["content-type"]`).

### `Request(method: String, target: String, path: String, query: String, version: String, headers: Headers, body: [UInt8], peer: String)`
Reference `class` representing an incoming HTTP request.
* `method: String`, `target: String`, `path: String`, `query: String`, `version: String`, `headers: Headers`, `body: [UInt8]`, `peer: String`.
* `header(self, name: String) -> String?` — case-insensitive header lookup.
* `query_param(self, name: String) -> String?` — URL-decoded query value (`+` maps to space; bare key returns `""`).
* `segments(self) -> [String]` — non-empty URL-decoded `/`-separated path segments.
* `route(self, method: String, pattern: String) -> [String]?` — matches HTTP `method` and `/.../:param` path pattern, returning captured parameter values or `null`.
* `body_text(self) -> String?` — body decoded as UTF-8, or `null`.
* `body_json(self) -> Result<Json, StdError>` / `body_as<T>(self) -> Result<T, StdError>` — parses body as JSON (`Err(InvalidData)` on invalid UTF-8/JSON) or reflects into `T`.

### `Response(status: Int, headers: Headers, body: [UInt8], upgrade: Bool)`
Reference `class` representing an HTTP response (the server adds `content-length` and `connection`).
* `status: Int`, `headers: Headers`, `body: [UInt8]`, `upgrade: Bool` (`true` for WebSocket upgrade).
* `Response.bytes(status: Int, content_type: String, body: [UInt8]) -> Response` — response with explicit `content-type` and body bytes.
* `Response.text(status: Int, text: String) -> Response` — `text/plain; charset=utf-8` response.
* `Response.html(status: Int, text: String) -> Response` — `text/html; charset=utf-8` response.
* `Response.json(status: Int, value: Json) -> Response` — `application/json` response.
* `Response.from_json<T>(status: Int, value: T) -> Result<Response, StdError>` — reflects and encodes `value` as `application/json`.
* `Response.empty(status: Int) -> Response` — empty-body response with no headers.
* `Response.redirect(location: String) -> Response` — `302` redirect with `location` header.
* `Response.upgrade_to_websocket() -> Response` — `101` marker (`upgrade: true`) signaling `Server` to upgrade the connection.
* `with_header(self, name: String, value: String) -> Response` — copy with header appended.
* `header(self, name: String) -> String?`, `body_text(self) -> String?`, `body_json(self) -> Result<Json, StdError>`, `body_as<T>(self) -> Result<T, StdError>`.

### Client (`net.http.client`)

### `Options(timeout_ms: Int = 30000, max_redirects: Int = 0, roots: String = "", max_body: Int = 67108864)`
Value `struct` configuring HTTP/WebSocket client requests.
* `timeout_ms: Int` — connect/read/write timeout in ms (default `30000`).
* `max_redirects: Int` — maximum redirect hops followed (default `0`).
* `roots: String` — additional PEM root certificates trusted alongside bundled roots (default `""`).
* `max_body: Int` — maximum accepted response body bytes (default `67108864`, 64 MiB).

#### `send(method: String, address: String, headers: [(String, String)] = [], body: [UInt8] = [], options: Options = Options()) -> Result<Response, StdError>`
Sends an HTTP/1.1 request (`connection: close`), follows up to `max_redirects` (`303`, or `301`/`302` after `POST`, becomes `GET` with empty body), and closes the socket before returning. Returns `Err` on invalid URL, transport/TLS error, malformed HTTP, or body exceeding `max_body`.
* `method: String` — HTTP method verb.
* `address: String` — target `http://` or `https://` URL.
* `headers: [(String, String)]` — extra request headers.
* `body: [UInt8]` — request body bytes.
* `options: Options` — timeout, redirect, TLS, and size limits.

#### `get(address: String, options: Options = Options()) -> Result<Response, StdError>`
Sends a `GET` request to `address`.
* `address: String` — target URL.
* `options: Options` — request options.

#### `post(address: String, body: [UInt8], content_type: String, options: Options = Options()) -> Result<Response, StdError>`
Sends a `POST` request with `content-type` header and `body`.
* `address: String` — target URL.
* `body: [UInt8]` — payload bytes.
* `content_type: String` — MIME media type header value.
* `options: Options` — request options.

#### `connect_websocket(address: String, options: Options = Options()) -> Result<WebSocket, StdError>`
Connects to a `ws://` or `wss://` URL, completes the RFC 6455 upgrade handshake, clears socket timeout (`-1`), and returns a client `WebSocket` (closes wire on failure).
* `address: String` — `ws://` or `wss://` target URL.
* `options: Options` — timeout and TLS trust options.

### Server (`net.http.server`)

### `Server`
Concurrent HTTP/1.1 server (`priv` fields; defaults: `30` s I/O timeout, `8` MiB max request body, keep-alive enabled, spawns one task per connection, answers `HEAD` via `GET` handler without body, responds `400`/`413`/`431` on invalid/oversized requests).

* `Server.new(handler: Send fn(Request) -> Response) -> Server` — creates server dispatching requests to `handler`.
* `Server.with_state<S>(state: S, handler: Send fn(Mutex<S>, Request) -> Response, sockets: (Send fn(Mutex<S>, Request, var WebSocket) -> Null)? = null) -> Server` — creates server sharing `Mutex<S>` across handler and optional WebSocket connections.
* `with_sockets(self, sockets: Send fn(Request, var WebSocket) -> Null) -> Server` — returns copy with WebSocket upgrade handler invoked when `handler` returns `Response.upgrade_to_websocket()`.
* `with_tls(self, acceptor: TlsAcceptor) -> Server` — returns copy accepting TLS on each incoming connection.
* `with_limits(self, timeout_ms: Int, max_body: Int) -> Server` — returns copy overriding connection I/O timeout and max request body size.
* `serve(self, listener: TcpListener) -> Result<Null, StdError>` — accepts connections (`100` ms accept timeout poll) until `stop()` is called; returns `Err` on non-timeout accept errors.
* `stop(self)` — signals `serve` to exit after the current `100` ms accept window while letting in-flight requests finish.
