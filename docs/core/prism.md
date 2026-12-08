# `prism`

WebGPU (`wgpu`) compute and rendering engine (`mote_std/prism/rust/`, `extern "prism"`). Provides explicit 32-bit GPU math types, `comptime` WGSL struct/vertex reflection, a pure-Mote TypeGPU-style shader builder, auto-layout compute and render pipelines, textures/samplers/depth/MRT/MSAA, and windowed swapchain presentation via `pane.Window.open_raw`.

```mote,ignore
import { Event, KEY_ESCAPE, Window } from pane
import { Color, RenderSpec, Vec2f, Vec4f, device } from prism

struct Vert { pos: Vec2f, color: Vec4f }

var win = Window.open_raw(640, 480, "Prism").unwrap()
let nh = win.native_handle().unwrap()
with dev = device().unwrap() {
    var surf = dev.surface(nh.kind, nh.display, nh.window, nh.pixel_width, nh.pixel_height).unwrap()
    let pipe = dev.render(RenderSpec.new(wgsl).vertex<Vert>().target(surf.format())).unwrap()
    let vb = dev.vertex_buffer(verts).unwrap()
    surf.frame(Color.black(), |var pass| {
        pass.use_kernel(pipe)?
        pass.vertices(vb)?
        return pass.draw(3)
    }).unwrap()
}
win.close()
```

---

## 32-Bit GPU Types & Schemas (`prism.types`, `prism.schema`)

WGSL uses 32-bit scalars (`f32`, `i32`, `u32`), whereas Mote's `Float`/`Int` are 64-bit. `assert_gpu_flat<T>()` rejects non-flat types and 64-bit `Int`/`Float` at compile time.

* `Vec2f` (`x, y: Float32`), `Vec3f` (`x, y, z, _pad: Float32` — 16-byte aligned for WGSL), `Vec4f` (`x, y, z, w: Float32`). Constructors: `.new(...)`, `.splat(v)`.
* `Vec2i`/`Vec3i`/`Vec4i` (`Int32`) and `Vec2u`/`Vec3u`/`Vec4u` (`UInt32`) with `.new(...)` (`Vec3*` includes 4-byte `_pad`).
* `Mat4f` (`c0, c1, c2, c3: Vec4f` column-major 4×4 matrix), `Mat4f.identity()`.
* Normalized packed vertex attribute types: `Unorm16x2` (`x, y: UInt16`), `Unorm16x4` (`x, y, z, w: UInt16`), `Unorm8x4` (`r, g, b, a: UInt8`). Fixed-size arrays `[UInt16; 2]`, `[UInt16; 4]`, `[Int16; 2]`, `[Int16; 4]`, `[UInt8; 4]`, `[Int8; 4]` are also supported as vertex attributes in `RenderSpec.vertex<V>()`.
* `wgsl_struct<T>(name: String? = null) -> String` — emits WGSL `struct` from `@fields(T)` at `comptime`.
* `validate_uniform_layout<T>() -> Result<Null, StdError>` — checks `std140` 16-byte struct size alignment.
* `bind_layout(group: Int = 0) -> BindLayoutBuilder` — manual layout builder (`.uniform<T>(slot, name)`, `.storage_read<T>(slot, name)`, `.storage_rw<T>(slot, name)`, `.texture(slot, name)`, `.sampler(slot, name)`, `.entries()`, `.to_wgsl_preamble()`).
* Binding kind constants: `BIND_UNIFORM`, `BIND_STORAGE_READ`, `BIND_STORAGE_RW`, `BIND_TEXTURE_2D`, `BIND_SAMPLER`, `BIND_TEXTURE_DEPTH`, `BIND_SAMPLER_COMPARE`, `BIND_STORAGE_TEX_RW`, `BIND_TEXTURE_CUBE`, `BIND_TEXTURE_2D_ARRAY`, `BIND_TEXTURE_3D`, `BIND_TEXTURE_2D_UINT`.

---

## Shader Builder (`prism.builder`)

Pure-Mote eDSL emitting inspectable WGSL (`ShaderSpec.to_wgsl()`) with zero GPU calls required for unit tests:

* `compute(wx, wy, wz, |var s| { ... }) -> ShaderSpec`, `vertex(|var s| { ... }) -> ShaderSpec`, `fragment(|var s| { ... }) -> ShaderSpec`.
* `ShaderBuilder`: `.uniform<T>(g, b)`, `.storage_read<T>(g, b)`, `.storage_rw<T>(g, b)`, `.global_invocation_id()`, `.local_invocation_id()`, `.workgroup_id()`, `.var_f32(v)` / `var_u32` / `var_i32`, `.workgroup_array<T, N>(name)`, `.if_(cond, || ...)`, `.if_else(cond, || ..., || ...)`, `.for_range(start, end, |i| ...)`, `.while_(cond, || ...)`, `.workgroup_barrier()`, `.storage_barrier()`, `.raw_stmt(s)` / `.raw_expr<T>(s)`.
* `Expr<T>`: arithmetic (`+`, `-`, `*`, `/`, `%`, `-x`), bitwise (`&`, `|`, `^`, `<<`, `>>`), comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), `.and(b)`, `.or(b)`, `.not()`, `.to_f32()`, `.to_u32()`, `.to_i32()`, vector `.x()`/`.y()`/`.z()`/`.w()`.
* `Var<T>`: `.val()`, `.set(v)`, `.add_assign(v)`.

---

## Device & Buffers (`prism.device`, `prism.buffer`)

* `device() -> Result<Device, StdError>` — opens the default `wgpu::Device` (hardware adapter with software fallback). Implements `Closeable` (`with dev = device()? { ... }`) and automatically frees all tracked resources created on it.
* `Device`:
  * `adapter_name(self) -> String`, `wait_idle(self) -> Result<Null, StdError>`.
  * `uniform<T>(self, value: T) -> Result<GpuBuffer<T>, StdError>`.
  * `storage<T>(self, src: [T])`, `storage_from_mem<T>(self, src: Buffer<T>)`, `storage_empty<T>(self, count: Int)`.
  * `vertex_buffer<V>(self, src: [V])`, `index_buffer(self, src: [UInt32])`, `index_buffer_u16(self, src: [UInt16])`.
  * `buffer<T>(self, count: Int, usage: Int)`, `buffer_from_array<T>(self, src: [T], usage: Int)`, `buffer_from_mem<T>(self, src: Buffer<T>, usage: Int)`.
  * Usage flags: `USAGE_MAP_READ`, `USAGE_MAP_WRITE`, `USAGE_COPY_SRC`, `USAGE_COPY_DST`, `USAGE_INDEX`, `USAGE_VERTEX`, `USAGE_UNIFORM`, `USAGE_STORAGE`, `USAGE_INDIRECT`.
* `GpuBuffer<T>` (`Closeable`): `.raw()`, `.len()`, `.size_bytes()`, `.upload_array(src)`, `.upload_buffer(src)`, `.upload_range(first, src: Buffer<T>)`, `.upload_array_range(first, src: [T])`, `.upload_value(v)`, `.download_buffer(var dst)`, `.to_array() -> Result<[T], StdError>` (`upload_range` requires 4-byte aligned byte offset and byte length, returning `ErrorKind.InvalidData` otherwise).

---

## Compute Pipelines (`prism.kernel`, `prism.pipeline`)

* `dev.compile(spec: ShaderSpec) -> Result<ComputeKernel, StdError>` — compiles a `ShaderSpec` using its derived bindings.
* `dev.compile_wgsl_auto(wgsl: String, wx: Int = 1, wy: Int = 1, wz: Int = 1, entry: String = "main") -> Result<ComputeKernel, StdError>` — compiles raw WGSL and derives the bind group layout automatically.
* `dev.compile_wgsl(wgsl: String, bindings: List<BindEntryDesc>, wx = 1, wy = 1, wz = 1, entry = "main") -> Result<ComputeKernel, StdError>`.
* `ComputeKernel` (`Closeable`): `.bind() -> BindBuilder` (`.add(slot, buf)`, `.add_slice(slot, buf, off, count)`, `.texture(slot, tex)`, `.sampler(slot, smp)`, `.build() -> Result<ComputeJob, StdError>`).
* `ComputeJob` (`Closeable`): `.dispatch(gx, gy = 1, gz = 1)`, `.dispatch_for(nx, ny = 1, nz = 1)`, `.record_on(enc, gx, gy = 1, gz = 1)`.
* `ComputePass`: `.set_pipeline(p)`, `.set_bind_group(g)`, `.dispatch(gx, gy = 1, gz = 1)`, `.dispatch_indirect(args: GpuBuffer<UInt32>, offset = 0)`.

---

## Textures, Samplers & Rendering (`prism.render`, `prism.render_kernel`, `prism.encoder`)

### Constants
* Formats: `FORMAT_RGBA8`, `FORMAT_RGBA8_SRGB`, `FORMAT_BGRA8`, `FORMAT_BGRA8_SRGB`, `FORMAT_RGBA16F`, `FORMAT_RGBA32F`, `FORMAT_R8`, `FORMAT_RG8`, `FORMAT_R32F`, `FORMAT_DEPTH32F`, `FORMAT_DEPTH24_STENCIL8`, `FORMAT_R32UINT`, `FORMAT_RG32UINT`, `FORMAT_RGBA32UINT` (blending disabled automatically on integer formats).
* Texture usage & dimensions: `TEX_RENDER`, `TEX_BINDING`, `TEX_COPY_SRC`, `TEX_COPY_DST`, `TEX_STORAGE`; `TEX_DIM_2D`, `TEX_DIM_2D_ARRAY`, `TEX_DIM_CUBE`, `TEX_DIM_3D`.
* Pipeline state: `TOPOLOGY_TRIANGLES`, `TOPOLOGY_TRIANGLE_STRIP`, `TOPOLOGY_LINES`, `TOPOLOGY_POINTS`; `BLEND_NONE`, `BLEND_ALPHA`, `BLEND_ADDITIVE`; `CULL_NONE`, `CULL_BACK`, `CULL_FRONT`; `COMPARE_NONE`..`COMPARE_ALWAYS`; `STEP_VERTEX`, `STEP_INSTANCE`; `INDEX_U16`, `INDEX_U32`; vertex formats `VERT_F32`..`VERT_U32X4`, `VERT_U16X2`, `VERT_U16X4`, `VERT_S16X2`, `VERT_S16X4`, `VERT_UNORM16X2`, `VERT_UNORM16X4`, `VERT_U8X4`, `VERT_S8X4`, `VERT_UNORM8X4`.
* Samplers: `FILTER_NEAREST`, `FILTER_LINEAR`; `ADDRESS_CLAMP`, `ADDRESS_REPEAT`, `ADDRESS_MIRROR`.

### Textures & Samplers
* `dev.render_target(w, h)`, `dev.depth_texture(w, h, format = FORMAT_DEPTH32F)`, `dev.msaa_target(w, h, samples = 4, format = FORMAT_RGBA8)`, `dev.texture(w, h, usage)`, `dev.texture_ex(w, h, depth_or_layers, mip_levels, sample_count, dim, format, usage)`.
* `Texture` (`Closeable`): `.width()`, `.height()`, `.upload_rgba(pixels)`, `.upload_region(mip, layer, pixels)`, `.view(base_mip = 0, mip_count = 1, base_layer = 0, layer_count = 1, dim = TEX_DIM_2D)`, `.read_rgba() -> Result<[UInt8], StdError>`, `.read_bytes(byte_len: Int) -> Result<[UInt8], StdError>`, `.draw(clear: Color?, body)`, `.draw_depth(clear: Color?, depth, depth_clear, body)`.
* `dev.generate_mipmaps(tex, mip_levels)` — generates mip chain `1..mip_levels` via blit passes.
* `dev.sampler(...)`, `dev.sampler_linear()`, `dev.sampler_nearest()`.

### Fluent Render Pipelines (`RenderSpec`, `RenderKernel`, `RenderJob`)
* `RenderSpec.new(wgsl)` — fluent builder:
  * `.fragment(wgsl)`, `.entries(vs, fs)` (defaults `"vs_main"`, `"fs_main"`).
  * `.vertex<V>(start_location = 0)`, `.instance<I>(start_location = 0)` — derives `@location`, `VERT_*`, and byte offsets from `@fields(V)` at `comptime`.
  * `.blend_alpha()`, `.blend_additive()`, `.blend_none()`, `.cull_back()`, `.cull_front()`, `.cull_none()`, `.topology(t)`.
  * `.target(format)`, `.targets(formats: [Int])` (MRT), `.no_color()` (depth-only pipeline without fragment entry), `.msaa(samples = 4)`, `.depth(format = FORMAT_DEPTH32F, write = true, compare = COMPARE_LESS)`, `.layout(explicit_layout)`.
* `dev.render(spec: RenderSpec) -> Result<RenderKernel, StdError>`.
* `RenderKernel.bind(group: Int = 0) -> Result<RenderBindBuilder, StdError>` — `.add(slot, buf)`, `.add_slice(...)`, `.texture(slot, tex)`, `.sampler(slot, smp)`, `.build() -> Result<RenderJob, StdError>`, `.build_group() -> Result<BindGroup, StdError>`.

### Command Encoding (`CommandEncoder`, `RenderPass`, `PassDesc`)
* `PassDesc.to(target)`, `PassDesc.depth_only(depth, clear_val = 1.0)`, `PassDesc.depth_only_load(depth)` — `.clear(color)`, `.depth(depth_tex, clear_val = 1.0)`, `.depth_load(depth_tex)`, `.resolve(resolve_tex)`, `.also(extra_target, clear = null)`.
* `CommandEncoder` (`Closeable`): `.compute_pass(body)`, `.render_pass(target, body)`, `.render_pass_clear(target, color, body)`, `.render_pass_with(desc: PassDesc, body)`, `.dispatch_compute(...)`, `.copy_buffer(...)`, `.copy_texture(src, dst, w, h, ...)`, `.submit()`, `.submit_and_wait()`, `.submit_and_read(...)`, `.submit_and_read_texture(tex)`, `.submit_and_wait_ns()`.
* `RenderPass`: `.use_job(job)`, `.use_kernel(kernel)`, `.set_pipeline(p)`, `.set_bind_group(idx, g)`, `.vertices(buf, slot = 0)`, `.set_vertex_buffer_range(slot, buf, first, count)`, `.indices(buf)`, `.set_index_buffer_range(buf, first, count)`, `.indices_u16(buf)`, `.set_index_buffer_u16_range(buf, first, count)`, `.set_viewport(x, y, w, h, min_d = 0.0, max_d = 1.0)`, `.set_scissor(x, y, w, h)`, `.draw(vertices, instances = 1)`, `.draw_indexed(indices, instances = 1)`, `.draw_indexed_ex(indices, instances, first_index, base_vertex, first_instance)`, `.draw_indirect(args, offset = 0)`, `.draw_indexed_indirect(args, offset = 0)`, `.multi_draw_indexed_indirect(args, offset, count)` (falls back to looped `draw_indexed_indirect` when `MULTI_DRAW_INDIRECT` is unsupported).

---

## Windowed Presentation (`prism.surface`)

* `dev.surface(kind: Int, display: Int, window: Int, width: Int, height: Int) -> Result<Surface, StdError>` — wraps a raw OS window handle (from `pane.Window.open_raw` + `win.native_handle()`) as a `wgpu::Surface` swapchain (`Closeable`).
* `Surface`: `.format() -> Int`, `.width() -> Int`, `.height() -> Int`, `.resize(w, h) -> Result<Null, StdError>`, `.set_present_mode(mode: Int) -> Result<Int, StdError>` (`PRESENT_FIFO`, `PRESENT_MAILBOX`, `PRESENT_IMMEDIATE`; falls back to `PRESENT_FIFO` if unsupported and returns the mode in effect), `.frame(clear: Color?, body) -> Result<Null, StdError>`, `.frame_depth(clear: Color?, depth, depth_clear, body) -> Result<Null, StdError>`, `.frame_with(body: fn(CommandEncoder, Texture) -> Result<Null, StdError>) -> Result<Null, StdError>` (multi-pass frame with single submit + present).
