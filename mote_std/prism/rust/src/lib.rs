//! Native `wgpu` C-ABI runtime for `mote_std/prism`.
#![allow(clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

const BIND_UNIFORM: i64 = 0;
const BIND_STORAGE_READ: i64 = 1;
const BIND_STORAGE_RW: i64 = 2;
const BIND_TEXTURE_2D: i64 = 3;
const BIND_SAMPLER: i64 = 4;
const BIND_TEXTURE_DEPTH: i64 = 5;
const BIND_SAMPLER_COMPARE: i64 = 6;
const BIND_STORAGE_TEX_RW: i64 = 7;
const BIND_TEXTURE_CUBE: i64 = 8;
const BIND_TEXTURE_2D_ARRAY: i64 = 9;
const BIND_TEXTURE_3D: i64 = 10;
const BIND_TEXTURE_2D_UINT: i64 = 11;

const BIND_RES_BUFFER: i64 = 0;
const BIND_RES_TEXTURE: i64 = 1;
const BIND_RES_SAMPLER: i64 = 2;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_error(msg: impl Into<String>) {
    let msg = msg.into();
    LAST_ERROR.with(|cell| *cell.borrow_mut() = msg);
}

fn clear_error() {
    LAST_ERROR.with(|cell| cell.borrow_mut().clear());
}

struct TimestampState {
    query_set: wgpu::QuerySet,
    resolve_buf: wgpu::Buffer,
    read_buf: wgpu::Buffer,
    period_ns: f32,
}

struct DeviceEntry {
    instance: Arc<wgpu::Instance>,
    adapter: Arc<wgpu::Adapter>,
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    adapter_name: String,
    staging: Mutex<Option<(Arc<wgpu::Buffer>, u64)>>,
    timestamp: Option<Arc<TimestampState>>,
    has_multi_draw_indirect: bool,
}

impl DeviceEntry {
    fn get_or_grow_staging(&self, aligned: u64) -> Arc<wgpu::Buffer> {
        let mut guard = self.staging.lock().expect("staging mutex");
        if let Some((buf, cap)) = guard.as_ref()
            && *cap >= aligned
        {
            return Arc::clone(buf);
        }
        let old_cap = guard.as_ref().map_or(0, |(_, c)| *c);
        let new_cap = aligned.max(old_cap.saturating_mul(2));
        let buf = Arc::new(self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mote_prism_staging"),
            size: new_cap,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *guard = Some((Arc::clone(&buf), new_cap));
        buf
    }
}

struct BufferEntry {
    buffer: Arc<wgpu::Buffer>,
    size: u64,
}

enum RecordedOp {
    Dispatch {
        pipeline: Arc<wgpu::ComputePipeline>,
        group: Arc<wgpu::BindGroup>,
        gx: u32,
        gy: u32,
        gz: u32,
    },
    DispatchIndirect {
        pipeline: Arc<wgpu::ComputePipeline>,
        group: Arc<wgpu::BindGroup>,
        indirect_buffer: Arc<wgpu::Buffer>,
        indirect_offset: u64,
    },
    CopyBuffer {
        src: Arc<wgpu::Buffer>,
        src_off: u64,
        dst: Arc<wgpu::Buffer>,
        dst_off: u64,
        size: u64,
    },
    CopyTexture {
        src: Arc<wgpu::Texture>,
        src_mip: u32,
        src_layer: u32,
        dst: Arc<wgpu::Texture>,
        dst_mip: u32,
        dst_layer: u32,
        w: u32,
        h: u32,
        layers: u32,
    },
    Render(RenderRec),
}

struct TextureEntry {
    texture: Option<Arc<wgpu::Texture>>,
    view: Arc<wgpu::TextureView>,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    depth_or_layers: u32,
    mip_levels: u32,
}

enum DrawCmd {
    SetPipeline(Arc<wgpu::RenderPipeline>),
    SetBindGroup(u32, Arc<wgpu::BindGroup>),
    SetVertexBuffer { slot: u32, buffer: Arc<wgpu::Buffer>, offset: u64, size: Option<u64> },
    SetIndexBuffer { buffer: Arc<wgpu::Buffer>, format: wgpu::IndexFormat, offset: u64, size: Option<u64> },
    SetViewport { x: f32, y: f32, w: f32, h: f32, min_depth: f32, max_depth: f32 },
    SetScissor { x: u32, y: u32, w: u32, h: u32 },
    Draw { vertices: u32, instances: u32 },
    DrawIndexed { indices: u32, instances: u32, first_index: u32, base_vertex: i32, first_instance: u32 },
    DrawIndirect { indirect_buffer: Arc<wgpu::Buffer>, indirect_offset: u64 },
    DrawIndexedIndirect { indirect_buffer: Arc<wgpu::Buffer>, indirect_offset: u64 },
    MultiDrawIndexedIndirect { indirect_buffer: Arc<wgpu::Buffer>, indirect_offset: u64, count: u32 },
}

struct ColorTargetRec {
    view: Arc<wgpu::TextureView>,
    resolve: Option<Arc<wgpu::TextureView>>,
    clear: Option<wgpu::Color>,
}

struct RenderRec {
    targets: Vec<ColorTargetRec>,
    depth: Option<(Arc<wgpu::TextureView>, Option<f32>)>,
    cmds: Vec<DrawCmd>,
}

struct EncoderEntry {
    ops: Vec<RecordedOp>,
    pass: Option<RenderRec>,
}

struct SurfaceEntry {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    supported_present_modes: Vec<wgpu::PresentMode>,
    current: Option<wgpu::SurfaceTexture>,
}

#[derive(Default)]
struct State {
    next_id: i64,
    devices: HashMap<i64, DeviceEntry>,
    buffers: HashMap<i64, BufferEntry>,
    shaders: HashMap<i64, Arc<wgpu::ShaderModule>>,
    layouts: HashMap<i64, Arc<wgpu::BindGroupLayout>>,
    groups: HashMap<i64, Arc<wgpu::BindGroup>>,
    pipelines: HashMap<i64, Arc<wgpu::ComputePipeline>>,
    render_pipelines: HashMap<i64, Arc<wgpu::RenderPipeline>>,
    textures: HashMap<i64, TextureEntry>,
    samplers: HashMap<i64, Arc<wgpu::Sampler>>,
    surfaces: HashMap<i64, SurfaceEntry>,
    encoders: HashMap<i64, EncoderEntry>,
}

impl State {
    fn alloc_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn write_out(text: &str, out: *mut u8, cap: i64) -> i64 {
    let bytes = text.as_bytes();
    if cap > 0 && !out.is_null() {
        let count = bytes.len().min(cap as usize);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, count) };
    }
    bytes.len() as i64
}

fn usage_from_bits(bits: i64) -> wgpu::BufferUsages {
    let mut u = wgpu::BufferUsages::empty();
    if bits & 1 != 0 { u |= wgpu::BufferUsages::MAP_READ; }
    if bits & 2 != 0 { u |= wgpu::BufferUsages::MAP_WRITE; }
    if bits & 4 != 0 { u |= wgpu::BufferUsages::COPY_SRC; }
    if bits & 8 != 0 { u |= wgpu::BufferUsages::COPY_DST; }
    if bits & 16 != 0 { u |= wgpu::BufferUsages::INDEX; }
    if bits & 32 != 0 { u |= wgpu::BufferUsages::VERTEX; }
    if bits & 64 != 0 { u |= wgpu::BufferUsages::UNIFORM; }
    if bits & 128 != 0 { u |= wgpu::BufferUsages::STORAGE; }
    if bits & 256 != 0 { u |= wgpu::BufferUsages::INDIRECT; }
    u
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_last_error(out: *mut u8, cap: i64) -> i64 {
    LAST_ERROR.with(|cell| write_out(&cell.borrow(), out, cap))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_device_create() -> i64 {
    clear_error();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .or_else(|| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: true,
            compatible_surface: None,
        }))
    });
    let Some(adapter) = adapter else {
        set_error("no suitable wgpu adapter found");
        return 0;
    };
    let info = adapter.get_info();
    let adapter_name = format!("{} ({:?})", info.name, info.backend);
    let has_ts = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let has_mdi = adapter.features().contains(wgpu::Features::MULTI_DRAW_INDIRECT);
    let mut required_features = wgpu::Features::empty();
    if has_ts {
        required_features |= wgpu::Features::TIMESTAMP_QUERY;
    }
    if has_mdi {
        required_features |= wgpu::Features::MULTI_DRAW_INDIRECT;
    }
    let Ok((device, queue)) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: None,
            required_features,
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    )) else {
        set_error("wgpu request_device failed");
        return 0;
    };
    let timestamp = if has_ts {
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("mote_prism_ts_queries"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolve_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mote_prism_ts_resolve"),
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mote_prism_ts_read"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let period_ns = queue.get_timestamp_period();
        Some(Arc::new(TimestampState { query_set, resolve_buf, read_buf, period_ns }))
    } else {
        None
    };
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.devices.insert(
        id,
        DeviceEntry {
            instance: Arc::new(instance),
            adapter: Arc::new(adapter),
            device: Arc::new(device),
            queue: Arc::new(queue),
            adapter_name,
            staging: Mutex::new(None),
            timestamp,
            has_multi_draw_indirect: has_mdi,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_device_free(dev: i64) -> i64 {
    state().lock().expect("gpu state").devices.remove(&dev);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_device_poll(dev: i64) -> i64 {
    clear_error();
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        Arc::clone(&d.device)
    };
    device.poll(wgpu::Maintain::Wait);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_device_adapter_name(dev: i64, out: *mut u8, cap: i64) -> i64 {
    let st = state().lock().expect("gpu state");
    let Some(entry) = st.devices.get(&dev) else { return 0 };
    write_out(&entry.adapter_name, out, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_buffer_create(dev: i64, size_bytes: i64, usage: i64) -> i64 {
    clear_error();
    if size_bytes <= 0 {
        set_error("buffer size must be positive");
        return 0;
    }
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    let size = (size_bytes as u64).next_multiple_of(4);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: usage_from_bits(usage),
        mapped_at_creation: false,
    });
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.buffers.insert(
        id,
        BufferEntry {
            buffer: Arc::new(buffer),
            size,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_buffer_write(dev: i64, buf: i64, offset_bytes: i64, data: *const u8, byte_len: i64) -> i64 {
    clear_error();
    if byte_len <= 0 {
        return 0;
    }
    if data.is_null() || offset_bytes < 0 {
        set_error("invalid write pointer or offset");
        return -1;
    }
    let (queue, buffer, buf_size) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        (Arc::clone(&d.queue), Arc::clone(&b.buffer), b.size)
    };
    let off = offset_bytes as u64;
    let len = byte_len as u64;
    if off % 4 != 0 || len % 4 != 0 {
        set_error("write offset and size must be multiples of 4");
        return -1;
    }
    if off.saturating_add(len) > buf_size {
        set_error("write out of buffer bounds");
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts(data, byte_len as usize) };
    queue.write_buffer(&buffer, off, slice);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_buffer_read(dev: i64, buf: i64, offset_bytes: i64, out: *mut u8, byte_len: i64) -> i64 {
    clear_error();
    if byte_len <= 0 {
        return 0;
    }
    if out.is_null() || offset_bytes < 0 {
        set_error("invalid read pointer or offset");
        return -1;
    }
    let (device, queue, src_buf, buf_size, staging) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        let off = offset_bytes as u64;
        let len = byte_len as u64;
        if off.saturating_add(len) > b.size {
            set_error("read out of buffer bounds");
            return -1;
        }
        let aligned = len.next_multiple_of(4);
        let staging = d.get_or_grow_staging(aligned);
        (Arc::clone(&d.device), Arc::clone(&d.queue), Arc::clone(&b.buffer), b.size, staging)
    };
    let off = offset_bytes as u64;
    let len = byte_len as u64;
    let _ = buf_size;
    let aligned = len.next_multiple_of(4);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(&src_buf, off, &staging, 0, aligned);
    queue.submit(Some(encoder.finish()));

    let slice = staging.slice(..len);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    match rx.recv() {
        Ok(Ok(())) => {
            let mapped = slice.get_mapped_range();
            unsafe { std::ptr::copy_nonoverlapping(mapped.as_ptr(), out, byte_len as usize) };
            drop(mapped);
            staging.unmap();
            0
        }
        Ok(Err(e)) => {
            set_error(format!("map_async failed: {e}"));
            -1
        }
        Err(_) => {
            set_error("map_async channel closed");
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_buffer_free(buf: i64) -> i64 {
    state().lock().expect("gpu state").buffers.remove(&buf);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_shader_create(dev: i64, ptr: *const u8, len: i64) -> i64 {
    clear_error();
    let bytes = if len <= 0 || ptr.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(ptr, len as usize) } };
    let Ok(wgsl) = std::str::from_utf8(bytes) else {
        set_error("WGSL source is not valid UTF-8");
        return 0;
    };
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(wgsl)),
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.shaders.insert(id, Arc::new(module));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_shader_free(shader: i64) -> i64 {
    state().lock().expect("gpu state").shaders.remove(&shader);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_bind_group_layout_create(
    dev: i64,
    b_ptr: *const i64,
    b_len: i64,
    k_ptr: *const i64,
    k_len: i64,
) -> i64 {
    clear_error();
    if b_len != k_len || b_len < 0 {
        set_error("mismatched bind group layout arrays");
        return 0;
    }
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    let n = b_len as usize;
    let bindings = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(b_ptr, n) } };
    let kinds = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(k_ptr, n) } };
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        let (visibility, ty) = match kinds[i] {
            BIND_UNIFORM => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            BIND_STORAGE_READ => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            BIND_STORAGE_RW => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            BIND_TEXTURE_2D => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            BIND_SAMPLER => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            BIND_TEXTURE_DEPTH => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            BIND_SAMPLER_COMPARE => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
            ),
            BIND_STORAGE_TEX_RW => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
            ),
            BIND_TEXTURE_CUBE => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::Cube,
                    multisampled: false,
                },
            ),
            BIND_TEXTURE_2D_ARRAY => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            BIND_TEXTURE_3D => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
            ),
            BIND_TEXTURE_2D_UINT => (
                wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            other => {
                set_error(format!("unknown binding kind: {other}"));
                return 0;
            }
        };
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: bindings[i] as u32,
            visibility,
            ty,
            count: None,
        });
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    });
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.layouts.insert(id, Arc::new(layout));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_bind_group_layout_free(layout: i64) -> i64 {
    state().lock().expect("gpu state").layouts.remove(&layout);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_bind_group_create(
    dev: i64,
    layout: i64,
    b_ptr: *const i64,
    b_len: i64,
    buf_ptr: *const i64,
    buf_len: i64,
    off_ptr: *const i64,
    off_len: i64,
    sz_ptr: *const i64,
    sz_len: i64,
) -> i64 {
    clear_error();
    if b_len < 0 || b_len != buf_len || b_len != off_len || b_len != sz_len {
        set_error("mismatched bind group entry arrays");
        return 0;
    }
    let n = b_len as usize;
    let bindings = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(b_ptr, n) } };
    let buf_ids = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(buf_ptr, n) } };
    let offsets = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(off_ptr, n) } };
    let sizes = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(sz_ptr, n) } };

    let (device, layout_arc, bufs) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        let Some(l) = st.layouts.get(&layout) else {
            set_error("invalid bind group layout handle");
            return 0;
        };
        let mut bufs = Vec::with_capacity(n);
        for &bid in buf_ids {
            let Some(b) = st.buffers.get(&bid) else {
                set_error("invalid buffer handle in bind group");
                return 0;
            };
            bufs.push(Arc::clone(&b.buffer));
        }
        (Arc::clone(&d.device), Arc::clone(l), bufs)
    };

    let entries: Vec<wgpu::BindGroupEntry> = (0..n)
        .map(|i| wgpu::BindGroupEntry {
            binding: bindings[i] as u32,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &bufs[i],
                offset: offsets[i].max(0) as u64,
                size: if sizes[i] > 0 { std::num::NonZeroU64::new(sizes[i] as u64) } else { None },
            }),
        })
        .collect();

    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout_arc,
        entries: &entries,
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.groups.insert(id, Arc::new(group));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_bind_group_create_ex(
    dev: i64,
    layout: i64,
    b_ptr: *const i64,
    b_len: i64,
    k_ptr: *const i64,
    k_len: i64,
    h_ptr: *const i64,
    h_len: i64,
    off_ptr: *const i64,
    off_len: i64,
    sz_ptr: *const i64,
    sz_len: i64,
) -> i64 {
    clear_error();
    if b_len < 0 || b_len != k_len || b_len != h_len || b_len != off_len || b_len != sz_len {
        set_error("mismatched bind group entry arrays");
        return 0;
    }
    let n = b_len as usize;
    let bindings = unsafe { int_arg(b_ptr, b_len) };
    let kinds = unsafe { int_arg(k_ptr, k_len) };
    let handles = unsafe { int_arg(h_ptr, h_len) };
    let offsets = unsafe { int_arg(off_ptr, off_len) };
    let sizes = unsafe { int_arg(sz_ptr, sz_len) };

    enum ResRef {
        Buf(Arc<wgpu::Buffer>),
        Tex(Arc<wgpu::TextureView>),
        Smp(Arc<wgpu::Sampler>),
    }

    let (device, layout_arc, resources) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        let Some(l) = st.layouts.get(&layout) else {
            set_error("invalid bind group layout handle");
            return 0;
        };
        let mut resources = Vec::with_capacity(n);
        for i in 0..n {
            let r = match kinds[i] {
                BIND_RES_BUFFER => {
                    let Some(b) = st.buffers.get(&handles[i]) else {
                        set_error("invalid buffer handle in bind group");
                        return 0;
                    };
                    ResRef::Buf(Arc::clone(&b.buffer))
                }
                BIND_RES_TEXTURE => {
                    let Some(t) = st.textures.get(&handles[i]) else {
                        set_error("invalid texture handle in bind group");
                        return 0;
                    };
                    ResRef::Tex(Arc::clone(&t.view))
                }
                BIND_RES_SAMPLER => {
                    let Some(s) = st.samplers.get(&handles[i]) else {
                        set_error("invalid sampler handle in bind group");
                        return 0;
                    };
                    ResRef::Smp(Arc::clone(s))
                }
                other => {
                    set_error(format!("unknown bind resource kind: {other}"));
                    return 0;
                }
            };
            resources.push(r);
        }
        (Arc::clone(&d.device), Arc::clone(l), resources)
    };

    let entries: Vec<wgpu::BindGroupEntry> = (0..n)
        .map(|i| {
            let resource = match &resources[i] {
                ResRef::Buf(buf) => wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: buf,
                    offset: offsets[i].max(0) as u64,
                    size: if sizes[i] > 0 { std::num::NonZeroU64::new(sizes[i] as u64) } else { None },
                }),
                ResRef::Tex(view) => wgpu::BindingResource::TextureView(view),
                ResRef::Smp(smp) => wgpu::BindingResource::Sampler(smp),
            };
            wgpu::BindGroupEntry {
                binding: bindings[i] as u32,
                resource,
            }
        })
        .collect();

    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout_arc,
        entries: &entries,
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.groups.insert(id, Arc::new(group));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_bind_group_free(group: i64) -> i64 {
    state().lock().expect("gpu state").groups.remove(&group);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_compute_pipeline_create(
    dev: i64,
    layout: i64,
    shader: i64,
    ptr: *const u8,
    len: i64,
) -> i64 {
    clear_error();
    let bytes = if len <= 0 || ptr.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(ptr, len as usize) } };
    let Ok(entry_point) = std::str::from_utf8(bytes) else {
        set_error("entry point is not valid UTF-8");
        return 0;
    };
    let (device, layout_arc, shader_arc) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        let layout_arc = if layout == 0 {
            None
        } else {
            let Some(l) = st.layouts.get(&layout) else {
                set_error("invalid bind group layout handle");
                return 0;
            };
            Some(Arc::clone(l))
        };
        let Some(s) = st.shaders.get(&shader) else {
            set_error("invalid shader handle");
            return 0;
        };
        (Arc::clone(&d.device), layout_arc, Arc::clone(s))
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipe_layout = layout_arc.as_ref().map(|l| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&**l],
            push_constant_ranges: &[],
        })
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: pipe_layout.as_ref(),
        module: &shader_arc,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.pipelines.insert(id, Arc::new(pipeline));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_compute_pipeline_bind_layout(pipeline: i64, group: i64) -> i64 {
    clear_error();
    let pipe = {
        let st = state().lock().expect("gpu state");
        let Some(p) = st.pipelines.get(&pipeline) else {
            set_error("invalid compute pipeline handle");
            return 0;
        };
        Arc::clone(p)
    };
    let layout = pipe.get_bind_group_layout(group.max(0) as u32);
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.layouts.insert(id, Arc::new(layout));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_compute_pipeline_free(pipeline: i64) -> i64 {
    state().lock().expect("gpu state").pipelines.remove(&pipeline);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_create(dev: i64) -> i64 {
    clear_error();
    let mut st = state().lock().expect("gpu state");
    if !st.devices.contains_key(&dev) {
        set_error("invalid device handle");
        return 0;
    }
    let id = st.alloc_id();
    st.encoders.insert(id, EncoderEntry { ops: Vec::new(), pass: None });
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_dispatch(
    encoder: i64,
    pipeline: i64,
    group: i64,
    gx: i64,
    gy: i64,
    gz: i64,
) -> i64 {
    clear_error();
    let mut st = state().lock().expect("gpu state");
    let Some(p) = st.pipelines.get(&pipeline).cloned() else {
        set_error("invalid pipeline handle");
        return -1;
    };
    let Some(g) = st.groups.get(&group).cloned() else {
        set_error("invalid bind group handle");
        return -1;
    };
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    enc.ops.push(RecordedOp::Dispatch {
        pipeline: p,
        group: g,
        gx: gx.max(1) as u32,
        gy: gy.max(1) as u32,
        gz: gz.max(1) as u32,
    });
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_dispatch_indirect(
    encoder: i64,
    pipeline: i64,
    group: i64,
    buf: i64,
    offset_bytes: i64,
) -> i64 {
    clear_error();
    if offset_bytes < 0 || offset_bytes % 4 != 0 {
        set_error("indirect dispatch offset must be a non-negative multiple of 4");
        return -1;
    }
    let mut st = state().lock().expect("gpu state");
    let Some(p) = st.pipelines.get(&pipeline).cloned() else {
        set_error("invalid pipeline handle");
        return -1;
    };
    let Some(g) = st.groups.get(&group).cloned() else {
        set_error("invalid bind group handle");
        return -1;
    };
    let Some(b) = st.buffers.get(&buf) else {
        set_error("invalid buffer handle");
        return -1;
    };
    let off = offset_bytes as u64;
    if off.saturating_add(12) > b.size {
        set_error("indirect dispatch buffer out of bounds");
        return -1;
    }
    let indirect_buffer = Arc::clone(&b.buffer);
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    enc.ops.push(RecordedOp::DispatchIndirect {
        pipeline: p,
        group: g,
        indirect_buffer,
        indirect_offset: off,
    });
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_copy_buffer(
    encoder: i64,
    src: i64,
    src_off: i64,
    dst: i64,
    dst_off: i64,
    size_bytes: i64,
) -> i64 {
    clear_error();
    let mut st = state().lock().expect("gpu state");
    let Some(s) = st.buffers.get(&src).map(|b| Arc::clone(&b.buffer)) else {
        set_error("invalid source buffer handle");
        return -1;
    };
    let Some(d) = st.buffers.get(&dst).map(|b| Arc::clone(&b.buffer)) else {
        set_error("invalid destination buffer handle");
        return -1;
    };
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    enc.ops.push(RecordedOp::CopyBuffer {
        src: s,
        src_off: src_off.max(0) as u64,
        dst: d,
        dst_off: dst_off.max(0) as u64,
        size: size_bytes.max(0) as u64,
    });
    0
}

fn encode_ops(
    cmd: &mut wgpu::CommandEncoder,
    ops: &[RecordedOp],
    ts: Option<&wgpu::QuerySet>,
    has_multi_draw_indirect: bool,
) -> bool {
    let is_compute = |op: &RecordedOp| matches!(op, RecordedOp::Dispatch { .. } | RecordedOp::DispatchIndirect { .. });
    let first_pass = ops.iter().position(|op| is_compute(op) || matches!(op, RecordedOp::Render(_)));
    let last_pass = ops.iter().rposition(|op| is_compute(op) || matches!(op, RecordedOp::Render(_)));
    let mut i = 0;
    while i < ops.len() {
        match &ops[i] {
            RecordedOp::Dispatch { .. } | RecordedOp::DispatchIndirect { .. } => {
                let mut end = i + 1;
                while end < ops.len() && is_compute(&ops[end]) {
                    end += 1;
                }
                let timestamp_writes = ts.and_then(|qs| {
                    let beg = if Some(i) == first_pass { Some(0) } else { None };
                    let end_q = if last_pass.is_some_and(|last| last < end && last >= i) { Some(1) } else { None };
                    (beg.is_some() || end_q.is_some()).then_some(wgpu::ComputePassTimestampWrites {
                        query_set: qs,
                        beginning_of_pass_write_index: beg,
                        end_of_pass_write_index: end_q,
                    })
                });
                {
                    let mut pass = cmd.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: None,
                        timestamp_writes,
                    });
                    for op in &ops[i..end] {
                        match op {
                            RecordedOp::Dispatch { pipeline, group, gx, gy, gz } => {
                                pass.set_pipeline(pipeline);
                                pass.set_bind_group(0, &**group, &[]);
                                pass.dispatch_workgroups(*gx, *gy, *gz);
                            }
                            RecordedOp::DispatchIndirect { pipeline, group, indirect_buffer, indirect_offset } => {
                                pass.set_pipeline(pipeline);
                                pass.set_bind_group(0, &**group, &[]);
                                pass.dispatch_workgroups_indirect(indirect_buffer, *indirect_offset);
                            }
                            _ => {}
                        }
                    }
                }
                i = end;
            }
            RecordedOp::CopyBuffer { src, src_off, dst, dst_off, size } => {
                cmd.copy_buffer_to_buffer(src, *src_off, dst, *dst_off, *size);
                i += 1;
            }
            RecordedOp::CopyTexture { src, src_mip, src_layer, dst, dst_mip, dst_layer, w, h, layers } => {
                cmd.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: src,
                        mip_level: *src_mip,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: *src_layer },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture: dst,
                        mip_level: *dst_mip,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: *dst_layer },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: *layers },
                );
                i += 1;
            }
            RecordedOp::Render(rec) => {
                let color_attachments: Vec<Option<wgpu::RenderPassColorAttachment>> = rec
                    .targets
                    .iter()
                    .map(|t| {
                        let load = match t.clear {
                            Some(color) => wgpu::LoadOp::Clear(color),
                            None => wgpu::LoadOp::Load,
                        };
                        Some(wgpu::RenderPassColorAttachment {
                            view: &t.view,
                            resolve_target: t.resolve.as_deref(),
                            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                        })
                    })
                    .collect();
                let depth_stencil_attachment = rec.depth.as_ref().map(|(view, clear_val)| {
                    let depth_load = match clear_val {
                        Some(d) => wgpu::LoadOp::Clear(*d),
                        None => wgpu::LoadOp::Load,
                    };
                    wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations {
                            load: depth_load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }
                });
                let timestamp_writes = ts.and_then(|qs| {
                    let beg = if Some(i) == first_pass { Some(0) } else { None };
                    let end_q = if Some(i) == last_pass { Some(1) } else { None };
                    (beg.is_some() || end_q.is_some()).then_some(wgpu::RenderPassTimestampWrites {
                        query_set: qs,
                        beginning_of_pass_write_index: beg,
                        end_of_pass_write_index: end_q,
                    })
                });
                let mut pass = cmd.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &color_attachments,
                    depth_stencil_attachment,
                    timestamp_writes,
                    occlusion_query_set: None,
                });
                for draw in &rec.cmds {
                    match draw {
                        DrawCmd::SetPipeline(p) => pass.set_pipeline(p),
                        DrawCmd::SetBindGroup(index, g) => pass.set_bind_group(*index, &**g, &[]),
                        DrawCmd::SetVertexBuffer { slot, buffer, offset, size } => {
                            let slice = match size {
                                Some(sz) => buffer.slice(*offset..(*offset + *sz)),
                                None => buffer.slice(*offset..),
                            };
                            pass.set_vertex_buffer(*slot, slice);
                        }
                        DrawCmd::SetIndexBuffer { buffer, format, offset, size } => {
                            let slice = match size {
                                Some(sz) => buffer.slice(*offset..(*offset + *sz)),
                                None => buffer.slice(*offset..),
                            };
                            pass.set_index_buffer(slice, *format);
                        }
                        DrawCmd::SetViewport { x, y, w, h, min_depth, max_depth } => {
                            pass.set_viewport(*x, *y, *w, *h, *min_depth, *max_depth);
                        }
                        DrawCmd::SetScissor { x, y, w, h } => {
                            pass.set_scissor_rect(*x, *y, *w, *h);
                        }
                        DrawCmd::Draw { vertices, instances } => pass.draw(0..*vertices, 0..*instances),
                        DrawCmd::DrawIndexed { indices, instances, first_index, base_vertex, first_instance } => {
                            pass.draw_indexed(*first_index..(*first_index + *indices), *base_vertex, *first_instance..(*first_instance + *instances));
                        }
                        DrawCmd::DrawIndirect { indirect_buffer, indirect_offset } => {
                            pass.draw_indirect(indirect_buffer, *indirect_offset);
                        }
                        DrawCmd::DrawIndexedIndirect { indirect_buffer, indirect_offset } => {
                            pass.draw_indexed_indirect(indirect_buffer, *indirect_offset);
                        }
                        DrawCmd::MultiDrawIndexedIndirect { indirect_buffer, indirect_offset, count } => {
                            if has_multi_draw_indirect {
                                pass.multi_draw_indexed_indirect(indirect_buffer, *indirect_offset, *count);
                            } else {
                                for k in 0..*count {
                                    pass.draw_indexed_indirect(indirect_buffer, *indirect_offset + (k as u64) * 20);
                                }
                            }
                        }
                    }
                }
                drop(pass);
                i += 1;
            }
        }
    }
    first_pass.is_some()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_submit(dev: i64, encoder: i64) -> i64 {
    clear_error();
    let (device, queue, ops, has_mdi) = {
        let mut st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        let (device, queue, has_mdi) = (Arc::clone(&d.device), Arc::clone(&d.queue), d.has_multi_draw_indirect);
        let Some(enc) = st.encoders.get_mut(&encoder) else {
            set_error("invalid encoder handle");
            return -1;
        };
        (device, queue, std::mem::take(&mut enc.ops), has_mdi)
    };
    let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encode_ops(&mut cmd, &ops, None, has_mdi);
    queue.submit(Some(cmd.finish()));
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_submit_and_wait(dev: i64, encoder: i64) -> i64 {
    clear_error();
    let (device, queue, ops, has_mdi) = {
        let mut st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        let (device, queue, has_mdi) = (Arc::clone(&d.device), Arc::clone(&d.queue), d.has_multi_draw_indirect);
        let Some(enc) = st.encoders.get_mut(&encoder) else {
            set_error("invalid encoder handle");
            return -1;
        };
        (device, queue, std::mem::take(&mut enc.ops), has_mdi)
    };
    let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encode_ops(&mut cmd, &ops, None, has_mdi);
    queue.submit(Some(cmd.finish()));
    device.poll(wgpu::Maintain::Wait);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_submit_and_read(
    dev: i64,
    encoder: i64,
    src_buf: i64,
    offset_bytes: i64,
    out: *mut u8,
    byte_len: i64,
) -> i64 {
    clear_error();
    if byte_len < 0 || (byte_len > 0 && out.is_null()) || offset_bytes < 0 {
        set_error("invalid read pointer or offset");
        return -1;
    }
    let off = offset_bytes as u64;
    let len = byte_len as u64;
    let aligned = len.next_multiple_of(4);
    let (device, queue, ops, src, staging, has_mdi) = {
        let mut st = state().lock().expect("gpu state");
        let (device, queue, staging, has_mdi) = {
            let Some(d) = st.devices.get(&dev) else {
                set_error("invalid device handle");
                return -1;
            };
            let staging = if len > 0 { Some(d.get_or_grow_staging(aligned)) } else { None };
            (Arc::clone(&d.device), Arc::clone(&d.queue), staging, d.has_multi_draw_indirect)
        };
        let src = {
            let Some(b) = st.buffers.get(&src_buf) else {
                set_error("invalid buffer handle");
                return -1;
            };
            if off.saturating_add(len) > b.size {
                set_error("read out of buffer bounds");
                return -1;
            }
            Arc::clone(&b.buffer)
        };
        let Some(enc) = st.encoders.get_mut(&encoder) else {
            set_error("invalid encoder handle");
            return -1;
        };
        (device, queue, std::mem::take(&mut enc.ops), src, staging, has_mdi)
    };
    let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encode_ops(&mut cmd, &ops, None, has_mdi);
    if let Some(staging_buf) = staging.as_ref() {
        cmd.copy_buffer_to_buffer(&src, off, staging_buf, 0, aligned);
    }
    queue.submit(Some(cmd.finish()));
    let Some(staging_buf) = staging else {
        device.poll(wgpu::Maintain::Wait);
        return 0;
    };
    let slice = staging_buf.slice(..len);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    match rx.recv() {
        Ok(Ok(())) => {
            let mapped = slice.get_mapped_range();
            unsafe { std::ptr::copy_nonoverlapping(mapped.as_ptr(), out, byte_len as usize) };
            drop(mapped);
            staging_buf.unmap();
            0
        }
        Ok(Err(e)) => {
            set_error(format!("map_async failed: {e}"));
            -1
        }
        Err(_) => {
            set_error("map_async channel closed");
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_submit_and_wait_timed(dev: i64, encoder: i64) -> i64 {
    clear_error();
    let (device, queue, ops, ts, has_mdi) = {
        let mut st = state().lock().expect("gpu state");
        let (device, queue, ts, has_mdi) = {
            let Some(d) = st.devices.get(&dev) else {
                set_error("invalid device handle");
                return -1;
            };
            (Arc::clone(&d.device), Arc::clone(&d.queue), d.timestamp.as_ref().map(Arc::clone), d.has_multi_draw_indirect)
        };
        let Some(enc) = st.encoders.get_mut(&encoder) else {
            set_error("invalid encoder handle");
            return -1;
        };
        (device, queue, std::mem::take(&mut enc.ops), ts, has_mdi)
    };
    let Some(ts) = ts else {
        let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encode_ops(&mut cmd, &ops, None, has_mdi);
        queue.submit(Some(cmd.finish()));
        device.poll(wgpu::Maintain::Wait);
        return -2;
    };
    let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let had_dispatch = encode_ops(&mut cmd, &ops, Some(&ts.query_set), has_mdi);
    if !had_dispatch {
        queue.submit(Some(cmd.finish()));
        device.poll(wgpu::Maintain::Wait);
        return 0;
    }
    cmd.resolve_query_set(&ts.query_set, 0..2, &ts.resolve_buf, 0);
    cmd.copy_buffer_to_buffer(&ts.resolve_buf, 0, &ts.read_buf, 0, 16);
    queue.submit(Some(cmd.finish()));

    let slice = ts.read_buf.slice(..16);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    match rx.recv() {
        Ok(Ok(())) => {
            let mapped = slice.get_mapped_range();
            let t0 = u64::from_le_bytes(mapped[0..8].try_into().unwrap());
            let t1 = u64::from_le_bytes(mapped[8..16].try_into().unwrap());
            drop(mapped);
            ts.read_buf.unmap();
            ((t1.saturating_sub(t0) as f64) * (ts.period_ns as f64)).round() as i64
        }
        Ok(Err(e)) => {
            set_error(format!("timestamp map_async failed: {e}"));
            -1
        }
        Err(_) => {
            set_error("timestamp map_async channel closed");
            -1
        }
    }
}

fn texture_usage_from_bits(bits: i64) -> wgpu::TextureUsages {
    let mut u = wgpu::TextureUsages::empty();
    if bits & 1 != 0 { u |= wgpu::TextureUsages::RENDER_ATTACHMENT; }
    if bits & 2 != 0 { u |= wgpu::TextureUsages::TEXTURE_BINDING; }
    if bits & 4 != 0 { u |= wgpu::TextureUsages::COPY_SRC; }
    if bits & 8 != 0 { u |= wgpu::TextureUsages::COPY_DST; }
    if bits & 16 != 0 { u |= wgpu::TextureUsages::STORAGE_BINDING; }
    u
}

fn format_bpp(fmt: wgpu::TextureFormat) -> u32 {
    match fmt {
        wgpu::TextureFormat::R8Unorm => 1,
        wgpu::TextureFormat::Rg8Unorm => 2,
        wgpu::TextureFormat::Rgba8Unorm
        | wgpu::TextureFormat::Rgba8UnormSrgb
        | wgpu::TextureFormat::Bgra8Unorm
        | wgpu::TextureFormat::Bgra8UnormSrgb
        | wgpu::TextureFormat::R32Float
        | wgpu::TextureFormat::R32Uint
        | wgpu::TextureFormat::Depth32Float
        | wgpu::TextureFormat::Depth24PlusStencil8 => 4,
        wgpu::TextureFormat::Rgba16Float | wgpu::TextureFormat::Rg32Uint => 8,
        wgpu::TextureFormat::Rgba32Float | wgpu::TextureFormat::Rgba32Uint => 16,
        _ => 4,
    }
}

fn filter_mode(code: i64) -> Option<wgpu::FilterMode> {
    match code {
        0 => Some(wgpu::FilterMode::Nearest),
        1 => Some(wgpu::FilterMode::Linear),
        _ => None,
    }
}

fn address_mode(code: i64) -> Option<wgpu::AddressMode> {
    match code {
        0 => Some(wgpu::AddressMode::ClampToEdge),
        1 => Some(wgpu::AddressMode::Repeat),
        2 => Some(wgpu::AddressMode::MirrorRepeat),
        _ => None,
    }
}

fn compare_fn(code: i64) -> Option<wgpu::CompareFunction> {
    match code {
        1 => Some(wgpu::CompareFunction::Never),
        2 => Some(wgpu::CompareFunction::Less),
        3 => Some(wgpu::CompareFunction::Equal),
        4 => Some(wgpu::CompareFunction::LessEqual),
        5 => Some(wgpu::CompareFunction::Greater),
        6 => Some(wgpu::CompareFunction::NotEqual),
        7 => Some(wgpu::CompareFunction::GreaterEqual),
        8 => Some(wgpu::CompareFunction::Always),
        _ => None,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_sampler_create(
    dev: i64,
    filter_min: i64,
    filter_mag: i64,
    filter_mip: i64,
    address_u: i64,
    address_v: i64,
    address_w: i64,
    compare: i64,
) -> i64 {
    clear_error();
    let (Some(min_filter), Some(mag_filter), Some(mipmap_filter)) =
        (filter_mode(filter_min), filter_mode(filter_mag), filter_mode(filter_mip))
    else {
        set_error("unknown sampler filter mode");
        return 0;
    };
    let (Some(au), Some(av), Some(aw)) =
        (address_mode(address_u), address_mode(address_v), address_mode(address_w))
    else {
        set_error("unknown sampler address mode");
        return 0;
    };
    let cmp = if compare == 0 {
        None
    } else {
        let Some(c) = compare_fn(compare) else {
            set_error(format!("unknown compare function: {compare}"));
            return 0;
        };
        Some(c)
    };
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: None,
        address_mode_u: au,
        address_mode_v: av,
        address_mode_w: aw,
        mag_filter,
        min_filter,
        mipmap_filter,
        compare: cmp,
        ..Default::default()
    });
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.samplers.insert(id, Arc::new(sampler));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_sampler_free(sampler: i64) -> i64 {
    state().lock().expect("gpu state").samplers.remove(&sampler);
    0
}

fn texture_format(code: i64) -> Option<wgpu::TextureFormat> {
    match code {
        0 => Some(wgpu::TextureFormat::Rgba8Unorm),
        1 => Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        2 => Some(wgpu::TextureFormat::Bgra8Unorm),
        3 => Some(wgpu::TextureFormat::Bgra8UnormSrgb),
        4 => Some(wgpu::TextureFormat::Rgba16Float),
        5 => Some(wgpu::TextureFormat::Rgba32Float),
        6 => Some(wgpu::TextureFormat::R8Unorm),
        7 => Some(wgpu::TextureFormat::Rg8Unorm),
        8 => Some(wgpu::TextureFormat::R32Float),
        10 => Some(wgpu::TextureFormat::Depth32Float),
        11 => Some(wgpu::TextureFormat::Depth24PlusStencil8),
        12 => Some(wgpu::TextureFormat::R32Uint),
        13 => Some(wgpu::TextureFormat::Rg32Uint),
        14 => Some(wgpu::TextureFormat::Rgba32Uint),
        _ => None,
    }
}

fn vertex_format(code: i64) -> Option<wgpu::VertexFormat> {
    match code {
        0 => Some(wgpu::VertexFormat::Float32),
        1 => Some(wgpu::VertexFormat::Float32x2),
        2 => Some(wgpu::VertexFormat::Float32x3),
        3 => Some(wgpu::VertexFormat::Float32x4),
        4 => Some(wgpu::VertexFormat::Uint32),
        5 => Some(wgpu::VertexFormat::Unorm8x4),
        6 => Some(wgpu::VertexFormat::Sint32),
        7 => Some(wgpu::VertexFormat::Sint32x2),
        8 => Some(wgpu::VertexFormat::Sint32x3),
        9 => Some(wgpu::VertexFormat::Sint32x4),
        10 => Some(wgpu::VertexFormat::Uint32x2),
        11 => Some(wgpu::VertexFormat::Uint32x3),
        12 => Some(wgpu::VertexFormat::Uint32x4),
        13 => Some(wgpu::VertexFormat::Uint16x2),
        14 => Some(wgpu::VertexFormat::Uint16x4),
        15 => Some(wgpu::VertexFormat::Sint16x2),
        16 => Some(wgpu::VertexFormat::Sint16x4),
        17 => Some(wgpu::VertexFormat::Unorm16x2),
        18 => Some(wgpu::VertexFormat::Unorm16x4),
        19 => Some(wgpu::VertexFormat::Uint8x4),
        20 => Some(wgpu::VertexFormat::Sint8x4),
        _ => None,
    }
}

unsafe fn text_arg<'a>(ptr: *const u8, len: i64) -> Option<&'a str> {
    let bytes = if len <= 0 || ptr.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(ptr, len as usize) } };
    std::str::from_utf8(bytes).ok()
}

unsafe fn int_arg<'a>(ptr: *const i64, len: i64) -> &'a [i64] {
    if len <= 0 || ptr.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(ptr, len as usize) } }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_create_ex(
    dev: i64,
    width: i64,
    height: i64,
    depth_or_layers: i64,
    mip_levels: i64,
    sample_count: i64,
    dim: i64,
    format: i64,
    usage: i64,
) -> i64 {
    clear_error();
    if width <= 0 || height <= 0 || depth_or_layers <= 0 || mip_levels <= 0 {
        set_error("texture dimensions must be positive");
        return 0;
    }
    let Some(fmt) = texture_format(format) else {
        set_error(format!("unknown texture format: {format}"));
        return 0;
    };
    let (tex_dim, view_dim) = match dim {
        0 => (wgpu::TextureDimension::D2, wgpu::TextureViewDimension::D2),
        1 => (wgpu::TextureDimension::D2, wgpu::TextureViewDimension::D2Array),
        2 => (wgpu::TextureDimension::D2, wgpu::TextureViewDimension::Cube),
        3 => (wgpu::TextureDimension::D3, wgpu::TextureViewDimension::D3),
        other => {
            set_error(format!("unknown texture dimension: {other}"));
            return 0;
        }
    };
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: depth_or_layers as u32,
        },
        mip_level_count: mip_levels as u32,
        sample_count: sample_count.max(1) as u32,
        dimension: tex_dim,
        format: fmt,
        usage: texture_usage_from_bits(usage),
        view_formats: &[],
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(view_dim),
        ..Default::default()
    });
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.textures.insert(
        id,
        TextureEntry {
            texture: Some(Arc::new(texture)),
            view: Arc::new(view),
            format: fmt,
            width: width as u32,
            height: height as u32,
            depth_or_layers: depth_or_layers as u32,
            mip_levels: mip_levels as u32,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_create(dev: i64, width: i64, height: i64, format: i64, usage: i64) -> i64 {
    unsafe { prism_texture_create_ex(dev, width, height, 1, 1, 1, 0, format, usage) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_view_create(
    tex: i64,
    base_mip: i64,
    mip_count: i64,
    base_layer: i64,
    layer_count: i64,
    dim: i64,
) -> i64 {
    clear_error();
    let view_dim = match dim {
        0 => wgpu::TextureViewDimension::D2,
        1 => wgpu::TextureViewDimension::D2Array,
        2 => wgpu::TextureViewDimension::Cube,
        3 => wgpu::TextureViewDimension::D3,
        other => {
            set_error(format!("unknown texture view dimension: {other}"));
            return 0;
        }
    };
    let (texture, fmt, w, h, d, mips) = {
        let st = state().lock().expect("gpu state");
        let Some(t) = st.textures.get(&tex) else {
            set_error("invalid texture handle");
            return 0;
        };
        let Some(tex_arc) = t.texture.as_ref() else {
            set_error("cannot create sub-view of swapchain frame");
            return 0;
        };
        (Arc::clone(tex_arc), t.format, t.width, t.height, t.depth_or_layers, t.mip_levels)
    };
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(view_dim),
        base_mip_level: base_mip.max(0) as u32,
        mip_level_count: if mip_count > 0 { Some(mip_count as u32) } else { None },
        base_array_layer: base_layer.max(0) as u32,
        array_layer_count: if layer_count > 0 { Some(layer_count as u32) } else { None },
        ..Default::default()
    });
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.textures.insert(
        id,
        TextureEntry {
            texture: Some(texture),
            view: Arc::new(view),
            format: fmt,
            width: (w >> (base_mip.max(0) as u32)).max(1),
            height: (h >> (base_mip.max(0) as u32)).max(1),
            depth_or_layers: d,
            mip_levels: mips,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_write_region(dev: i64, tex: i64, mip: i64, layer: i64, data: *const u8, byte_len: i64) -> i64 {
    clear_error();
    let (queue, texture, fmt, w, h) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        let Some(t) = st.textures.get(&tex) else {
            set_error("invalid texture handle");
            return -1;
        };
        let Some(tex_arc) = t.texture.as_ref() else {
            set_error("cannot write directly to swapchain frame");
            return -1;
        };
        let mw = (t.width >> (mip.max(0) as u32)).max(1);
        let mh = (t.height >> (mip.max(0) as u32)).max(1);
        (Arc::clone(&d.queue), Arc::clone(tex_arc), t.format, mw, mh)
    };
    let bpp = format_bpp(fmt);
    if data.is_null() || byte_len != i64::from(w) * i64::from(h) * i64::from(bpp) {
        set_error("texture write size mismatch");
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts(data, byte_len as usize) };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: mip.max(0) as u32,
            origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 },
            aspect: wgpu::TextureAspect::All,
        },
        slice,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_write(dev: i64, tex: i64, data: *const u8, byte_len: i64) -> i64 {
    unsafe { prism_texture_write_region(dev, tex, 0, 0, data, byte_len) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_texture_free(tex: i64) -> i64 {
    state().lock().expect("gpu state").textures.remove(&tex);
    0
}

#[repr(C)]
pub struct RenderPassDescC {
    pub color_tex: i64,
    pub has_clear: i64,
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
    pub depth_tex: i64,
    pub depth_has_clear: i64,
    pub depth_clear: f64,
    pub resolve_tex: i64,
}

#[repr(C)]
pub struct RenderPipelineConfigC {
    pub layout: i64,
    pub vs: i64,
    pub fs: i64,
    pub format: i64,
    pub stride: i64,
    pub topology: i64,
    pub blend: i64,
    pub cull: i64,
    pub depth_format: i64,
    pub depth_write: i64,
    pub depth_compare: i64,
}

fn create_render_pipeline_v2_impl(
    dev: i64,
    cfg: &RenderPipelineConfigC,
    sample_count: i64,
    vs_entry: &str,
    fs_entry: &str,
    target_formats: &[i64],
    slot_strides: &[i64],
    slot_steps: &[i64],
    slot_attr_counts: &[i64],
    locations: &[i64],
    formats: &[i64],
    offsets: &[i64],
) -> i64 {
    if target_formats.is_empty() && cfg.depth_format < 0 {
        set_error("render pipeline requires at least one color target or a depth attachment");
        return 0;
    }
    let mut color_targets = Vec::with_capacity(target_formats.len());
    let blend_state = match cfg.blend {
        0 => None,
        1 => Some(wgpu::BlendState::ALPHA_BLENDING),
        2 => Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        other => {
            set_error(format!("unknown blend mode: {other}"));
            return 0;
        }
    };
    for &tf in target_formats {
        let Some(fmt) = texture_format(tf) else {
            set_error(format!("unknown texture format: {tf}"));
            return 0;
        };
        let is_int = matches!(
            fmt,
            wgpu::TextureFormat::R32Uint | wgpu::TextureFormat::Rg32Uint | wgpu::TextureFormat::Rgba32Uint
        );
        color_targets.push(Some(wgpu::ColorTargetState {
            format: fmt,
            blend: if is_int { None } else { blend_state },
            write_mask: wgpu::ColorWrites::ALL,
        }));
    }
    if locations.len() != formats.len() || locations.len() != offsets.len() {
        set_error("mismatched vertex attribute arrays");
        return 0;
    }
    if slot_strides.len() != slot_steps.len() || slot_strides.len() != slot_attr_counts.len() {
        set_error("mismatched vertex buffer slot arrays");
        return 0;
    }
    let mut all_attrs = Vec::with_capacity(locations.len());
    for i in 0..locations.len() {
        let Some(vf) = vertex_format(formats[i]) else {
            set_error(format!("unknown vertex format: {}", formats[i]));
            return 0;
        };
        all_attrs.push(wgpu::VertexAttribute {
            format: vf,
            offset: offsets[i].max(0) as u64,
            shader_location: locations[i] as u32,
        });
    }
    let mut slot_slices: Vec<(u64, wgpu::VertexStepMode, usize, usize)> = Vec::with_capacity(slot_strides.len());
    let mut cursor = 0usize;
    for s in 0..slot_strides.len() {
        let cnt = slot_attr_counts[s].max(0) as usize;
        if cursor + cnt > all_attrs.len() {
            set_error("vertex attribute count exceeds attribute array");
            return 0;
        }
        let step = if slot_steps[s] == 1 {
            wgpu::VertexStepMode::Instance
        } else {
            wgpu::VertexStepMode::Vertex
        };
        slot_slices.push((slot_strides[s].max(0) as u64, step, cursor, cursor + cnt));
        cursor += cnt;
    }
    let buffers: Vec<wgpu::VertexBufferLayout> = slot_slices
        .iter()
        .map(|&(stride, step_mode, start, end)| wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode,
            attributes: &all_attrs[start..end],
        })
        .collect();
    let topology = match cfg.topology {
        0 => wgpu::PrimitiveTopology::TriangleList,
        1 => wgpu::PrimitiveTopology::TriangleStrip,
        2 => wgpu::PrimitiveTopology::LineList,
        3 => wgpu::PrimitiveTopology::PointList,
        other => {
            set_error(format!("unknown topology: {other}"));
            return 0;
        }
    };
    let cull_mode = match cfg.cull {
        0 => None,
        1 => Some(wgpu::Face::Back),
        2 => Some(wgpu::Face::Front),
        other => {
            set_error(format!("unknown cull mode: {other}"));
            return 0;
        }
    };
    let depth_stencil = if cfg.depth_format < 0 {
        None
    } else {
        let Some(dfmt) = texture_format(cfg.depth_format) else {
            set_error(format!("unknown depth format: {}", cfg.depth_format));
            return 0;
        };
        let dcmp = compare_fn(cfg.depth_compare).unwrap_or(wgpu::CompareFunction::Less);
        Some(wgpu::DepthStencilState {
            format: dfmt,
            depth_write_enabled: cfg.depth_write != 0,
            depth_compare: dcmp,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        })
    };
    let (device, layout_arc, vs_arc, fs_arc) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        let layout_arc = if cfg.layout == 0 {
            None
        } else {
            let Some(l) = st.layouts.get(&cfg.layout) else {
                set_error("invalid bind group layout handle");
                return 0;
            };
            Some(Arc::clone(l))
        };
        let Some(v) = st.shaders.get(&cfg.vs) else {
            set_error("invalid vertex shader handle");
            return 0;
        };
        let fs_arc = if cfg.fs == 0 || fs_entry.is_empty() {
            None
        } else {
            let Some(f) = st.shaders.get(&cfg.fs) else {
                set_error("invalid fragment shader handle");
                return 0;
            };
            Some(Arc::clone(f))
        };
        (Arc::clone(&d.device), layout_arc, Arc::clone(v), fs_arc)
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipe_layout = layout_arc.as_ref().map(|l| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&**l],
            push_constant_ranges: &[],
        })
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: pipe_layout.as_ref(),
        vertex: wgpu::VertexState {
            module: &vs_arc,
            entry_point: Some(vs_entry),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil,
        multisample: wgpu::MultisampleState {
            count: sample_count.max(1) as u32,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: fs_arc.as_ref().map(|f| wgpu::FragmentState {
            module: f,
            entry_point: Some(fs_entry),
            compilation_options: Default::default(),
            targets: &color_targets,
        }),
        multiview: None,
        cache: None,
    });
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return 0;
    }
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.render_pipelines.insert(id, Arc::new(pipeline));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_pipeline_create_v2(
    dev: i64,
    cfg: *const RenderPipelineConfigC,
    sample_count: i64,
    vs_ptr: *const u8,
    vs_len: i64,
    fs_ptr: *const u8,
    fs_len: i64,
    tf_ptr: *const i64,
    tf_len: i64,
    ss_ptr: *const i64,
    ss_len: i64,
    st_ptr: *const i64,
    st_len: i64,
    sc_ptr: *const i64,
    sc_len: i64,
    loc_ptr: *const i64,
    loc_len: i64,
    fmt_ptr: *const i64,
    fmt_len: i64,
    off_ptr: *const i64,
    off_len: i64,
) -> i64 {
    clear_error();
    if cfg.is_null() {
        set_error("null render pipeline config");
        return 0;
    }
    let (Some(vs_entry), Some(fs_entry)) = (unsafe { text_arg(vs_ptr, vs_len) }, unsafe { text_arg(fs_ptr, fs_len) }) else {
        set_error("entry point is not valid UTF-8");
        return 0;
    };
    create_render_pipeline_v2_impl(
        dev,
        unsafe { &*cfg },
        sample_count,
        vs_entry,
        fs_entry,
        unsafe { int_arg(tf_ptr, tf_len) },
        unsafe { int_arg(ss_ptr, ss_len) },
        unsafe { int_arg(st_ptr, st_len) },
        unsafe { int_arg(sc_ptr, sc_len) },
        unsafe { int_arg(loc_ptr, loc_len) },
        unsafe { int_arg(fmt_ptr, fmt_len) },
        unsafe { int_arg(off_ptr, off_len) },
    )
}

fn create_render_pipeline_impl(
    dev: i64,
    cfg: &RenderPipelineConfigC,
    vs_entry: &str,
    fs_entry: &str,
    locations: &[i64],
    formats: &[i64],
    offsets: &[i64],
) -> i64 {
    let tf = [cfg.format];
    if locations.is_empty() {
        create_render_pipeline_v2_impl(dev, cfg, 1, vs_entry, fs_entry, &tf, &[], &[], &[], locations, formats, offsets)
    } else {
        let ss = [cfg.stride];
        let st = [0];
        let sc = [locations.len() as i64];
        create_render_pipeline_v2_impl(dev, cfg, 1, vs_entry, fs_entry, &tf, &ss, &st, &sc, locations, formats, offsets)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_pipeline_create_ex(
    dev: i64,
    cfg: *const RenderPipelineConfigC,
    vs_ptr: *const u8,
    vs_len: i64,
    fs_ptr: *const u8,
    fs_len: i64,
    loc_ptr: *const i64,
    loc_len: i64,
    fmt_ptr: *const i64,
    fmt_len: i64,
    off_ptr: *const i64,
    off_len: i64,
) -> i64 {
    clear_error();
    if cfg.is_null() {
        set_error("null render pipeline config");
        return 0;
    }
    let (Some(vs_entry), Some(fs_entry)) = (unsafe { text_arg(vs_ptr, vs_len) }, unsafe { text_arg(fs_ptr, fs_len) }) else {
        set_error("entry point is not valid UTF-8");
        return 0;
    };
    let locations = unsafe { int_arg(loc_ptr, loc_len) };
    let formats = unsafe { int_arg(fmt_ptr, fmt_len) };
    let offsets = unsafe { int_arg(off_ptr, off_len) };
    create_render_pipeline_impl(dev, unsafe { &*cfg }, vs_entry, fs_entry, locations, formats, offsets)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_pipeline_create(
    dev: i64,
    layout: i64,
    vs: i64,
    vs_ptr: *const u8,
    vs_len: i64,
    fs: i64,
    fs_ptr: *const u8,
    fs_len: i64,
    format: i64,
    stride: i64,
    loc_ptr: *const i64,
    loc_len: i64,
    fmt_ptr: *const i64,
    fmt_len: i64,
    off_ptr: *const i64,
    off_len: i64,
    topology: i64,
    blend: i64,
    cull: i64,
) -> i64 {
    clear_error();
    let (Some(vs_entry), Some(fs_entry)) = (unsafe { text_arg(vs_ptr, vs_len) }, unsafe { text_arg(fs_ptr, fs_len) }) else {
        set_error("entry point is not valid UTF-8");
        return 0;
    };
    let cfg = RenderPipelineConfigC {
        layout,
        vs,
        fs,
        format,
        stride,
        topology,
        blend,
        cull,
        depth_format: -1,
        depth_write: 0,
        depth_compare: 0,
    };
    let locations = unsafe { int_arg(loc_ptr, loc_len) };
    let formats = unsafe { int_arg(fmt_ptr, fmt_len) };
    let offsets = unsafe { int_arg(off_ptr, off_len) };
    create_render_pipeline_impl(dev, &cfg, vs_entry, fs_entry, locations, formats, offsets)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_pipeline_bind_layout(pipeline: i64, group: i64) -> i64 {
    clear_error();
    let pipe = {
        let st = state().lock().expect("gpu state");
        let Some(p) = st.render_pipelines.get(&pipeline) else {
            set_error("invalid render pipeline handle");
            return 0;
        };
        Arc::clone(p)
    };
    let layout = pipe.get_bind_group_layout(group.max(0) as u32);
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.layouts.insert(id, Arc::new(layout));
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_pipeline_free(pipeline: i64) -> i64 {
    state().lock().expect("gpu state").render_pipelines.remove(&pipeline);
    0
}

fn push_draw(encoder: i64, cmd: DrawCmd) -> i64 {
    let mut st = state().lock().expect("gpu state");
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    let Some(pass) = enc.pass.as_mut() else {
        set_error("no open render pass");
        return -1;
    };
    pass.cmds.push(cmd);
    0
}

fn render_begin_impl(encoder: i64, desc: &RenderPassDescC) -> i64 {
    let mut st = state().lock().expect("gpu state");
    let targets = if desc.color_tex == 0 {
        if desc.depth_tex == 0 {
            set_error("render pass requires at least one color or depth attachment");
            return -1;
        }
        Vec::new()
    } else {
        let Some(view) = st.textures.get(&desc.color_tex).map(|t| Arc::clone(&t.view)) else {
            set_error("invalid texture handle");
            return -1;
        };
        let resolve = if desc.resolve_tex != 0 {
            let Some(rv) = st.textures.get(&desc.resolve_tex).map(|t| Arc::clone(&t.view)) else {
                set_error("invalid resolve texture handle");
                return -1;
            };
            Some(rv)
        } else {
            None
        };
        let clear = (desc.has_clear != 0).then_some(wgpu::Color {
            r: desc.r,
            g: desc.g,
            b: desc.b,
            a: desc.a,
        });
        vec![ColorTargetRec { view, resolve, clear }]
    };
    let depth = if desc.depth_tex != 0 {
        let Some(dv) = st.textures.get(&desc.depth_tex).map(|t| Arc::clone(&t.view)) else {
            set_error("invalid depth texture handle");
            return -1;
        };
        let clear_val = (desc.depth_has_clear != 0).then_some(desc.depth_clear as f32);
        Some((dv, clear_val))
    } else {
        None
    };
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    if enc.pass.is_some() {
        set_error("a render pass is already open");
        return -1;
    }
    enc.pass = Some(RenderRec {
        targets,
        depth,
        cmds: Vec::new(),
    });
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_begin_mrt(
    encoder: i64,
    tex_ptr: *const i64,
    tex_len: i64,
    res_ptr: *const i64,
    res_len: i64,
    hc_ptr: *const i64,
    hc_len: i64,
    rgba_ptr: *const f64,
    rgba_len: i64,
    depth_tex: i64,
    depth_has_clear: i64,
    depth_clear: f64,
) -> i64 {
    clear_error();
    if tex_len <= 0 || tex_len != res_len || tex_len != hc_len || rgba_len != tex_len * 4 {
        set_error("mismatched MRT attachment arrays");
        return -1;
    }
    let tex_ids = unsafe { int_arg(tex_ptr, tex_len) };
    let res_ids = unsafe { int_arg(res_ptr, res_len) };
    let has_clears = unsafe { int_arg(hc_ptr, hc_len) };
    let rgba = if rgba_ptr.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(rgba_ptr, rgba_len as usize) } };
    let mut st = state().lock().expect("gpu state");
    let mut targets = Vec::with_capacity(tex_ids.len());
    for i in 0..tex_ids.len() {
        let Some(view) = st.textures.get(&tex_ids[i]).map(|t| Arc::clone(&t.view)) else {
            set_error("invalid color texture handle");
            return -1;
        };
        let resolve = if res_ids[i] != 0 {
            let Some(rv) = st.textures.get(&res_ids[i]).map(|t| Arc::clone(&t.view)) else {
                set_error("invalid resolve texture handle");
                return -1;
            };
            Some(rv)
        } else {
            None
        };
        let clear = (has_clears[i] != 0).then_some(wgpu::Color {
            r: rgba[i * 4],
            g: rgba[i * 4 + 1],
            b: rgba[i * 4 + 2],
            a: rgba[i * 4 + 3],
        });
        targets.push(ColorTargetRec { view, resolve, clear });
    }
    let depth = if depth_tex != 0 {
        let Some(dv) = st.textures.get(&depth_tex).map(|t| Arc::clone(&t.view)) else {
            set_error("invalid depth texture handle");
            return -1;
        };
        let clear_val = (depth_has_clear != 0).then_some(depth_clear as f32);
        Some((dv, clear_val))
    } else {
        None
    };
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    if enc.pass.is_some() {
        set_error("a render pass is already open");
        return -1;
    }
    enc.pass = Some(RenderRec { targets, depth, cmds: Vec::new() });
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_begin_ex(encoder: i64, desc: *const RenderPassDescC) -> i64 {
    clear_error();
    if desc.is_null() {
        set_error("null render pass descriptor");
        return -1;
    }
    render_begin_impl(encoder, unsafe { &*desc })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_begin(encoder: i64, tex: i64, has_clear: i64, r: f64, g: f64, b: f64, a: f64) -> i64 {
    clear_error();
    let desc = RenderPassDescC {
        color_tex: tex,
        has_clear,
        r,
        g,
        b,
        a,
        depth_tex: 0,
        depth_has_clear: 0,
        depth_clear: 1.0,
        resolve_tex: 0,
    };
    render_begin_impl(encoder, &desc)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_pipeline(encoder: i64, pipeline: i64) -> i64 {
    clear_error();
    let found = state().lock().expect("gpu state").render_pipelines.get(&pipeline).cloned();
    let Some(p) = found else {
        set_error("invalid render pipeline handle");
        return -1;
    };
    push_draw(encoder, DrawCmd::SetPipeline(p))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_bind_group(encoder: i64, index: i64, group: i64) -> i64 {
    clear_error();
    let found = state().lock().expect("gpu state").groups.get(&group).cloned();
    let Some(g) = found else {
        set_error("invalid bind group handle");
        return -1;
    };
    push_draw(encoder, DrawCmd::SetBindGroup(index.max(0) as u32, g))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_vertex_buffer(encoder: i64, slot: i64, buf: i64) -> i64 {
    clear_error();
    let found = state().lock().expect("gpu state").buffers.get(&buf).map(|b| Arc::clone(&b.buffer));
    let Some(b) = found else {
        set_error("invalid buffer handle");
        return -1;
    };
    push_draw(encoder, DrawCmd::SetVertexBuffer { slot: slot.max(0) as u32, buffer: b, offset: 0, size: None })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_vertex_buffer_range(
    encoder: i64,
    slot: i64,
    buf: i64,
    offset_bytes: i64,
    size_bytes: i64,
) -> i64 {
    clear_error();
    if offset_bytes < 0 || size_bytes < 0 || offset_bytes % 4 != 0 || size_bytes % 4 != 0 {
        set_error("vertex buffer offset and size must be non-negative multiples of 4");
        return -1;
    }
    let off = offset_bytes as u64;
    let sz = size_bytes as u64;
    let found = {
        let st = state().lock().expect("gpu state");
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        if off.saturating_add(sz) > b.size {
            set_error("vertex buffer range out of bounds");
            return -1;
        }
        Arc::clone(&b.buffer)
    };
    push_draw(encoder, DrawCmd::SetVertexBuffer { slot: slot.max(0) as u32, buffer: found, offset: off, size: Some(sz) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_index_buffer_ex(encoder: i64, buf: i64, index_format: i64) -> i64 {
    clear_error();
    let found = state().lock().expect("gpu state").buffers.get(&buf).map(|b| Arc::clone(&b.buffer));
    let Some(b) = found else {
        set_error("invalid buffer handle");
        return -1;
    };
    let fmt = if index_format == 0 { wgpu::IndexFormat::Uint16 } else { wgpu::IndexFormat::Uint32 };
    push_draw(encoder, DrawCmd::SetIndexBuffer { buffer: b, format: fmt, offset: 0, size: None })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_index_buffer_range(
    encoder: i64,
    buf: i64,
    index_format: i64,
    offset_bytes: i64,
    size_bytes: i64,
) -> i64 {
    clear_error();
    if offset_bytes < 0 || size_bytes < 0 || offset_bytes % 4 != 0 || size_bytes % 4 != 0 {
        set_error("index buffer offset and size must be non-negative multiples of 4");
        return -1;
    }
    let off = offset_bytes as u64;
    let sz = size_bytes as u64;
    let found = {
        let st = state().lock().expect("gpu state");
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        if off.saturating_add(sz) > b.size {
            set_error("index buffer range out of bounds");
            return -1;
        }
        Arc::clone(&b.buffer)
    };
    let fmt = if index_format == 0 { wgpu::IndexFormat::Uint16 } else { wgpu::IndexFormat::Uint32 };
    push_draw(encoder, DrawCmd::SetIndexBuffer { buffer: found, format: fmt, offset: off, size: Some(sz) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_index_buffer(encoder: i64, buf: i64) -> i64 {
    unsafe { prism_render_set_index_buffer_ex(encoder, buf, 1) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_viewport(encoder: i64, x: f64, y: f64, w: f64, h: f64, min_depth: f64, max_depth: f64) -> i64 {
    clear_error();
    push_draw(encoder, DrawCmd::SetViewport {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        min_depth: min_depth as f32,
        max_depth: max_depth as f32,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_set_scissor(encoder: i64, x: i64, y: i64, w: i64, h: i64) -> i64 {
    clear_error();
    push_draw(encoder, DrawCmd::SetScissor {
        x: x.max(0) as u32,
        y: y.max(0) as u32,
        w: w.max(0) as u32,
        h: h.max(0) as u32,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_draw(encoder: i64, vertices: i64, instances: i64) -> i64 {
    clear_error();
    push_draw(encoder, DrawCmd::Draw { vertices: vertices.max(0) as u32, instances: instances.max(1) as u32 })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_draw_indexed_ex(
    encoder: i64,
    indices: i64,
    instances: i64,
    first_index: i64,
    base_vertex: i64,
    first_instance: i64,
) -> i64 {
    clear_error();
    push_draw(
        encoder,
        DrawCmd::DrawIndexed {
            indices: indices.max(0) as u32,
            instances: instances.max(1) as u32,
            first_index: first_index.max(0) as u32,
            base_vertex: base_vertex as i32,
            first_instance: first_instance.max(0) as u32,
        },
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_draw_indexed(encoder: i64, indices: i64, instances: i64) -> i64 {
    unsafe { prism_render_draw_indexed_ex(encoder, indices, instances, 0, 0, 0) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_draw_indirect(encoder: i64, buf: i64, offset_bytes: i64) -> i64 {
    clear_error();
    if offset_bytes < 0 || offset_bytes % 4 != 0 {
        set_error("indirect draw offset must be a non-negative multiple of 4");
        return -1;
    }
    let off = offset_bytes as u64;
    let found = {
        let st = state().lock().expect("gpu state");
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        if off.saturating_add(16) > b.size {
            set_error("indirect draw buffer out of bounds");
            return -1;
        }
        Arc::clone(&b.buffer)
    };
    push_draw(encoder, DrawCmd::DrawIndirect { indirect_buffer: found, indirect_offset: off })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_draw_indexed_indirect(encoder: i64, buf: i64, offset_bytes: i64) -> i64 {
    clear_error();
    if offset_bytes < 0 || offset_bytes % 4 != 0 {
        set_error("indirect draw offset must be a non-negative multiple of 4");
        return -1;
    }
    let off = offset_bytes as u64;
    let found = {
        let st = state().lock().expect("gpu state");
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        if off.saturating_add(20) > b.size {
            set_error("indirect indexed draw buffer out of bounds");
            return -1;
        }
        Arc::clone(&b.buffer)
    };
    push_draw(encoder, DrawCmd::DrawIndexedIndirect { indirect_buffer: found, indirect_offset: off })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_multi_draw_indexed_indirect(
    encoder: i64,
    buf: i64,
    offset_bytes: i64,
    count: i64,
) -> i64 {
    clear_error();
    if offset_bytes < 0 || count < 0 || offset_bytes % 4 != 0 {
        set_error("multi-draw indirect offset must be a non-negative multiple of 4 and count >= 0");
        return -1;
    }
    let off = offset_bytes as u64;
    let cnt = count as u64;
    let found = {
        let st = state().lock().expect("gpu state");
        let Some(b) = st.buffers.get(&buf) else {
            set_error("invalid buffer handle");
            return -1;
        };
        if off.saturating_add(cnt.saturating_mul(20)) > b.size {
            set_error("multi-draw indirect buffer out of bounds");
            return -1;
        }
        Arc::clone(&b.buffer)
    };
    push_draw(encoder, DrawCmd::MultiDrawIndexedIndirect { indirect_buffer: found, indirect_offset: off, count: count as u32 })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_copy_texture(
    encoder: i64,
    src: i64,
    src_mip: i64,
    src_layer: i64,
    dst: i64,
    dst_mip: i64,
    dst_layer: i64,
    w: i64,
    h: i64,
    layers: i64,
) -> i64 {
    clear_error();
    let mut st = state().lock().expect("gpu state");
    let Some(s) = st.textures.get(&src).and_then(|t| t.texture.as_ref().map(Arc::clone)) else {
        set_error("invalid source texture handle");
        return -1;
    };
    let Some(d) = st.textures.get(&dst).and_then(|t| t.texture.as_ref().map(Arc::clone)) else {
        set_error("invalid destination texture handle");
        return -1;
    };
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    enc.ops.push(RecordedOp::CopyTexture {
        src: s,
        src_mip: src_mip.max(0) as u32,
        src_layer: src_layer.max(0) as u32,
        dst: d,
        dst_mip: dst_mip.max(0) as u32,
        dst_layer: dst_layer.max(0) as u32,
        w: w.max(1) as u32,
        h: h.max(1) as u32,
        layers: layers.max(1) as u32,
    });
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_render_end(encoder: i64) -> i64 {
    clear_error();
    let mut st = state().lock().expect("gpu state");
    let Some(enc) = st.encoders.get_mut(&encoder) else {
        set_error("invalid encoder handle");
        return -1;
    };
    let Some(rec) = enc.pass.take() else {
        set_error("no open render pass");
        return -1;
    };
    enc.ops.push(RecordedOp::Render(rec));
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_submit_and_read_texture(dev: i64, encoder: i64, tex: i64, out: *mut u8, byte_len: i64) -> i64 {
    clear_error();
    let (device, queue, ops, texture, fmt, w, h, staging, has_mdi) = {
        let mut st = state().lock().expect("gpu state");
        let (texture, fmt, w, h) = {
            let Some(t) = st.textures.get(&tex) else {
                set_error("invalid texture handle");
                return -1;
            };
            let Some(tex_arc) = t.texture.as_ref() else {
                set_error("cannot read back swapchain frame");
                return -1;
            };
            (Arc::clone(tex_arc), t.format, t.width, t.height)
        };
        let bpp = format_bpp(fmt);
        let row = w * bpp;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        if out.is_null() || byte_len != i64::from(row) * i64::from(h) {
            set_error("texture read size mismatch");
            return -1;
        }
        let (device, queue, staging, has_mdi) = {
            let Some(d) = st.devices.get(&dev) else {
                set_error("invalid device handle");
                return -1;
            };
            let staging = d.get_or_grow_staging(u64::from(padded) * u64::from(h));
            (Arc::clone(&d.device), Arc::clone(&d.queue), staging, d.has_multi_draw_indirect)
        };
        let Some(enc) = st.encoders.get_mut(&encoder) else {
            set_error("invalid encoder handle");
            return -1;
        };
        if enc.pass.is_some() {
            set_error("a render pass is still open");
            return -1;
        }
        (device, queue, std::mem::take(&mut enc.ops), texture, fmt, w, h, staging, has_mdi)
    };
    let row = w * format_bpp(fmt);
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut cmd = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encode_ops(&mut cmd, &ops, None, has_mdi);
    cmd.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit(Some(cmd.finish()));
    if let Some(err) = pollster::block_on(device.pop_error_scope()) {
        set_error(format!("{err}"));
        return -1;
    }
    let slice = staging.slice(..u64::from(padded) * u64::from(h));
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    match rx.recv() {
        Ok(Ok(())) => {
            let mapped = slice.get_mapped_range();
            for y in 0..h as usize {
                let src = &mapped[y * padded as usize..y * padded as usize + row as usize];
                unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), out.add(y * row as usize), row as usize) };
            }
            drop(mapped);
            staging.unmap();
            0
        }
        Ok(Err(e)) => {
            set_error(format!("map_async failed: {e}"));
            -1
        }
        Err(_) => {
            set_error("map_async channel closed");
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_encoder_free(encoder: i64) -> i64 {
    state().lock().expect("gpu state").encoders.remove(&encoder);
    0
}

fn format_code(fmt: wgpu::TextureFormat) -> i64 {
    match fmt {
        wgpu::TextureFormat::Rgba8Unorm => 0,
        wgpu::TextureFormat::Rgba8UnormSrgb => 1,
        wgpu::TextureFormat::Bgra8Unorm => 2,
        wgpu::TextureFormat::Bgra8UnormSrgb => 3,
        wgpu::TextureFormat::Rgba16Float => 4,
        wgpu::TextureFormat::Rgba32Float => 5,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_create(
    dev: i64,
    kind: i64,
    display: i64,
    window: i64,
    width: i64,
    height: i64,
) -> i64 {
    clear_error();
    if window == 0 {
        set_error("invalid native window handle");
        return 0;
    }
    use raw_window_handle::{
        RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
        Win32WindowHandle, WindowsDisplayHandle, XlibDisplayHandle, XlibWindowHandle,
    };
    let (raw_display, raw_window) = match kind {
        1 => {
            let Some(hwnd) = std::num::NonZeroIsize::new(window as isize) else {
                set_error("null Win32 HWND");
                return 0;
            };
            let mut wh = Win32WindowHandle::new(hwnd);
            wh.hinstance = std::num::NonZeroIsize::new(display as isize);
            (
                RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
                RawWindowHandle::Win32(wh),
            )
        }
        2 => {
            let d = std::ptr::NonNull::new(display as *mut std::ffi::c_void);
            let dh = XlibDisplayHandle::new(d, 0);
            let wh = XlibWindowHandle::new(window as std::ffi::c_ulong);
            (
                RawDisplayHandle::Xlib(dh),
                RawWindowHandle::Xlib(wh),
            )
        }
        3 => {
            let Some(wd) = std::ptr::NonNull::new(display as *mut std::ffi::c_void) else {
                set_error("null Wayland display");
                return 0;
            };
            let Some(ws) = std::ptr::NonNull::new(window as *mut std::ffi::c_void) else {
                set_error("null Wayland surface");
                return 0;
            };
            (
                RawDisplayHandle::Wayland(WaylandDisplayHandle::new(wd)),
                RawWindowHandle::Wayland(WaylandWindowHandle::new(ws)),
            )
        }
        other => {
            set_error(format!("unknown native window handle kind: {other}"));
            return 0;
        }
    };
    let (instance, adapter, device) = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        (Arc::clone(&d.instance), Arc::clone(&d.adapter), Arc::clone(&d.device))
    };
    let surface = match unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: raw_display,
            raw_window_handle: raw_window,
        })
    } {
        Ok(s) => s,
        Err(e) => {
            set_error(format!("create_surface failed: {e}"));
            return 0;
        }
    };
    let caps = surface.get_capabilities(&adapter);
    if caps.formats.is_empty() {
        set_error("surface has no supported formats with current adapter");
        return 0;
    }
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| matches!(f, wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
        .unwrap_or(caps.formats[0]);
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: width.max(1) as u32,
        height: height.max(1) as u32,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto),
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &config);
    let mut st = state().lock().expect("gpu state");
    let id = st.alloc_id();
    st.surfaces.insert(
        id,
        SurfaceEntry {
            surface,
            config,
            format,
            supported_present_modes: caps.present_modes,
            current: None,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_set_present_mode(dev: i64, surface: i64, mode: i64) -> i64 {
    clear_error();
    let requested = match mode {
        0 => wgpu::PresentMode::Fifo,
        1 => wgpu::PresentMode::Mailbox,
        2 => wgpu::PresentMode::Immediate,
        other => {
            set_error(format!("unknown present mode: {other}"));
            return -1;
        }
    };
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        Arc::clone(&d.device)
    };
    let mut st = state().lock().expect("gpu state");
    let Some(s) = st.surfaces.get_mut(&surface) else {
        set_error("invalid surface handle");
        return -1;
    };
    let effective = if s.supported_present_modes.contains(&requested) {
        requested
    } else {
        wgpu::PresentMode::Fifo
    };
    s.config.present_mode = effective;
    s.surface.configure(&device, &s.config);
    match effective {
        wgpu::PresentMode::Fifo => 0,
        wgpu::PresentMode::Mailbox => 1,
        wgpu::PresentMode::Immediate => 2,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_format(surface: i64) -> i64 {
    let st = state().lock().expect("gpu state");
    let Some(s) = st.surfaces.get(&surface) else { return -1 };
    format_code(s.format)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_resize(dev: i64, surface: i64, width: i64, height: i64) -> i64 {
    clear_error();
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return -1;
        };
        Arc::clone(&d.device)
    };
    let mut st = state().lock().expect("gpu state");
    let Some(s) = st.surfaces.get_mut(&surface) else {
        set_error("invalid surface handle");
        return -1;
    };
    s.config.width = width.max(1) as u32;
    s.config.height = height.max(1) as u32;
    s.surface.configure(&device, &s.config);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_acquire(dev: i64, surface: i64) -> i64 {
    clear_error();
    let device = {
        let st = state().lock().expect("gpu state");
        let Some(d) = st.devices.get(&dev) else {
            set_error("invalid device handle");
            return 0;
        };
        Arc::clone(&d.device)
    };
    let mut st = state().lock().expect("gpu state");
    let frame = {
        let Some(s) = st.surfaces.get_mut(&surface) else {
            set_error("invalid surface handle");
            return 0;
        };
        match s.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                s.surface.configure(&device, &s.config);
                match s.surface.get_current_texture() {
                    Ok(f) => f,
                    Err(e) => {
                        set_error(format!("surface acquire failed: {e}"));
                        return 0;
                    }
                }
            }
            Err(e) => {
                set_error(format!("surface acquire failed: {e}"));
                return 0;
            }
        }
    };
    let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
    let (fmt, w, h) = {
        let s = st.surfaces.get_mut(&surface).unwrap();
        let info = (s.format, s.config.width, s.config.height);
        s.current = Some(frame);
        info
    };
    let id = st.alloc_id();
    st.textures.insert(
        id,
        TextureEntry {
            texture: None,
            view: Arc::new(view),
            format: fmt,
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
        },
    );
    id
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_present(surface: i64, frame_tex: i64) -> i64 {
    clear_error();
    let frame = {
        let mut st = state().lock().expect("gpu state");
        st.textures.remove(&frame_tex);
        let Some(s) = st.surfaces.get_mut(&surface) else {
            set_error("invalid surface handle");
            return -1;
        };
        s.current.take()
    };
    if let Some(f) = frame {
        f.present();
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_surface_free(surface: i64) -> i64 {
    state().lock().expect("gpu state").surfaces.remove(&surface);
    0
}
