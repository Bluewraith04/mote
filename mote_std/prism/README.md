# `prism` — Unified Mote WebGPU Compute & Rendering

`mote_std/prism` provides a single-device, `wgpu`-backed GPU API for both compute and rendering (offscreen and windowed via `pane`).

## Quick Start: Compute

### Pure-Mote Shader Builder

```mote
import { compute, device } from prism

let spec = compute(64, 1, 1, |var s| {
    let a = s.storage_read<Float32>(0, 0)
    let b = s.storage_read<Float32>(0, 1)
    var out = s.storage_rw<Float32>(0, 2)
    let idx = s.global_invocation_id().x()
    out.set(idx, a[idx] + b[idx])
})

with dev = device().unwrap() {
    let kernel = dev.compile(spec).unwrap()
    let ba = dev.storage([1.0 as Float32, 2.0, 3.0, 4.0]).unwrap()
    let bb = dev.storage([10.0 as Float32, 20.0, 30.0, 40.0]).unwrap()
    let bout = dev.storage_empty<Float32>(4).unwrap()
    let job = kernel.bind().add(0, ba).add(1, bb).add(2, bout).build().unwrap()
    job.dispatch_for(4, 1, 1).unwrap()
    let res = bout.to_array().unwrap()
}
```

### Raw WGSL with Auto-Layout

```mote
let kernel = dev.compile_wgsl_auto(wgsl, 64, 1, 1).unwrap()
let job = kernel.bind().add(0, src_buf).add(1, dst_buf).build().unwrap()
job.dispatch_for(n, 1, 1).unwrap()
```

## Quick Start: Offscreen Render

`RenderSpec` derives vertex/instance attributes from `@fields(V)` at compile time and reflects bind group layouts automatically from WGSL:

```mote
import { Color, RenderSpec, Vec2f, Vec4f, device } from prism

struct Vertex {
    pos: Vec2f
    color: Vec4f
}

with dev = device().unwrap() {
    let pipe = dev.render(
        RenderSpec.new(wgsl)
            .vertex<Vertex>()
            .blend_alpha()
    ).unwrap()
    let vb = dev.vertex_buffer(verts).unwrap()
    let target = dev.render_target(512, 512).unwrap()
    target.draw(Color.black(), |var pass| {
        pass.use_kernel(pipe)?
        pass.vertices(vb)?
        return pass.draw(3)
    }).unwrap()
    let rgba = target.read_rgba().unwrap()
}
```

### Binding Uniforms, Textures & Samplers

```mote
let b = pipe.bind()?
let job = b
    .add(0, uniform_buf)
    .texture(1, tex)
    .sampler(2, smp)
    .build()?
```

### Depth, Instancing, MRT & MSAA

- **Depth**: `let depth = dev.depth_texture(w, h)?`, `RenderSpec.new(wgsl).depth()`, `target.draw_depth(clear, depth, 1.0, |var pass| ...)`
- **Instancing**: `RenderSpec.new(wgsl).vertex<Vert>(0).instance<Inst>(1)`, `dev.index_buffer_u16(idx)`, `pass.draw_indexed(6, instance_count)`
- **MRT**: `RenderSpec.new(wgsl).targets([FORMAT_RGBA8, FORMAT_RGBA8])`, `PassDesc.to(t0).clear(c0).also(t1, c1)`
- **MSAA**: `let msaa = dev.msaa_target(w, h, 4)`, `RenderSpec.new(wgsl).msaa(4)`, `PassDesc.to(msaa).clear(c).resolve(resolved)`
- **Storage Textures & Mips**: `TEX_STORAGE`, `dev.texture_ex(...)`, `tex.view(...)`, `dev.generate_mipmaps(tex, mips)`, `enc.copy_texture(...)`

## Windowed Presentation (`pane` + `prism.Surface`)

```mote
import { Event, KEY_ESCAPE, Window } from pane
import { Color, RenderSpec, device } from prism

var win = Window.open_raw(800, 600, "Mote Prism").unwrap()
let nh = win.native_handle().unwrap()
with dev = device().unwrap() {
    var surf = dev.surface(nh.kind, nh.display, nh.window, nh.pixel_width, nh.pixel_height).unwrap()
    let pipe = dev.render(RenderSpec.new(wgsl).target(surf.format())).unwrap()
    var running = true
    while running {
        surf.frame(Color.rgb(0.08, 0.1, 0.14), |var pass| {
            pass.use_kernel(pipe)?
            return pass.draw(3)
        }).unwrap()
        // Poll or handle win.next() (Resized -> surf.resize(...), Close/Escape -> running = false)
    }
}
win.close()
```

## Building & Testing

Linux:
```bash
bash tools/build-std-libs.sh prism
cargo run -q -p mote -- test mote_std/prism
```

Windows (`PowerShell`):
```powershell
.\tools\build-std-libs.ps1 prism
cargo run -q -p mote -- test mote_std\prism
```

## Examples

See [examples/](examples/) for runnable demos:
- `triangle`, `quad`, `cube`, `sprites`, `particles` (offscreen PPM output)
- `window` (live `pane.Window.open_raw` + `prism.Surface` window)
