//! Native ray-tracing structures (local, `VICTORY_BVH_NATIVE=1`; phase 1 of
//! a native builder, off by default).
//!
//! The title builds its structures with the console's builder
//! (`XboxBvhBuilder.dll`): 35 translated stages that write AMD's node format
//! into title memory, which the title's ray-walking shaders read. Here the
//! same builds are recorded again as DirectX ray tracing builds, at the same
//! place of the title's list, into buffers of ours: the card's own builder,
//! from the same vertices and indices (the host copies of the title's
//! buffers, brought up to date as a draw's are). The title's structures are
//! still made as before and are what its shaders read; these are made beside
//! them, to show that every build can be done natively and what it costs,
//! before shaders are given them (phase 2).
//!
//! - A bottom-level build: its geometries' vertex, index and transform
//!   addresses through their host copies ([`crate::shadow::find`]), built
//!   into a structure of ours kept for the title's address.
//! - A copy (the title compacts its structures): the destination names the
//!   source's structure.
//! - A top-level build: its instances (`D3D12_RAYTRACING_INSTANCE_DESC`, as
//!   the title wrote them before the call) with each bottom structure's title
//!   address replaced by ours; instances naming one we have not built are
//!   left out (counted).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::host::HostList;
use crate::object::Object;

/// Whether native builds are made (`VICTORY_BVH_NATIVE=1`).
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BVH_NATIVE").is_some_and(|v| v == "1"))
}

/// A triangle geometry of a bottom-level build, as the title described it
/// (`D3D12_RAYTRACING_GEOMETRY_DESC`), with title addresses.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub kind: u32,
    pub flags: u32,
    pub transform: u64,
    pub index_format: u32,
    pub vertex_format: u32,
    pub index_count: u32,
    pub vertex_count: u32,
    pub index_buffer: u64,
    pub vertex_start: u64,
    pub vertex_stride: u64,
}

/// One build the title asked for.
pub enum Build {
    Bottom { dest: u64, flags: u32, geometries: Vec<Geometry> },
    /// `instances`: 64 bytes each.
    Top { dest: u64, flags: u32, instances: Vec<u8> },
}

/// A structure of ours.
struct Native {
    buffer: ID3D12Resource,
    size: u64,
    gpu: u64,
}

#[derive(Default)]
struct State {
    /// By the title's address of the structure.
    structures: HashMap<u64, Native>,
    /// A compacted copy's title address: its source's.
    aliases: HashMap<u64, u64>,
    scratch: Option<(ID3D12Resource, u64, u64)>,
}

// SAFETY: D3D12 resources are free-threaded; the map is behind the mutex.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Since the start: bottom builds made, top builds made, bottom builds left
/// out (a geometry without a host copy), triangles, instances given,
/// instances left out (their bottom structure unknown), builds that failed,
/// bytes of structures held.
static STATS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static SAID: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn say() {
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(10)) {
        return;
    }
    *said = Some(std::time::Instant::now());
    let g = |i: usize| STATS[i].load(Relaxed);
    tracing::info!(
        "native ray-tracing builds (VICTORY_BVH_NATIVE): bottom {} built, {} left out (no host copy of a geometry); top {} built, {} instances given, {} left out (unknown bottom structure); {} failed; {} triangles; {} MB of structures",
        g(0),
        g(2),
        g(1),
        g(4),
        g(5),
        g(6),
        g(3),
        g(7) >> 20
    );
}

/// The title's structure copy `dst` (compaction) is `src`'s.
pub fn copied(dst: u64, src: u64) {
    if !on() || dst == src {
        return;
    }
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.get_or_insert_with(State::default).aliases.insert(dst, src);
}

/// Records `builds` at this place of the title's list `list`. False if the
/// list records nowhere.
pub fn builds(list: *const Object, builds: Vec<Build>) -> bool {
    if !on() || builds.is_empty() {
        return false;
    }
    crate::list::external(list, Box::new(move |host| record(host, &builds)))
}

fn bytes_of(format: u32) -> u64 {
    match DXGI_FORMAT(format as i32) {
        DXGI_FORMAT_R32G32B32_FLOAT => 12,
        DXGI_FORMAT_R32G32_FLOAT => 8,
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_SNORM => 8,
        DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_SNORM => 4,
        _ => 12,
    }
}

fn index_bytes(format: u32) -> u64 {
    match DXGI_FORMAT(format as i32) {
        DXGI_FORMAT_R16_UINT => 2,
        DXGI_FORMAT_R32_UINT => 4,
        _ => 0,
    }
}

/// The host address of `len` bytes of title memory at `at`, brought up to
/// date when `host` runs, as a draw's root view is (`draw.rs`).
fn host_address(host: &HostList, at: u64, len: u64) -> Option<u64> {
    let shadow = crate::shadow::find(at, len.max(1))?;
    let len = len.min(shadow.left(at));
    shadow.refresh(host, at, len);
    Some(shadow.gpu(at))
}

/// A buffer of the card's for structures (`state`) or scratch.
fn buffer(device: &ID3D12Device, size: u64, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(256),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a buffer of the card's.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.ok()?;
    if let Some(b) = &made {
        crate::host::name(b, || "native ray-tracing structure".into());
    }
    made
}

/// The structure of ours for the title's `dest`, at least `size` bytes; one
/// it outgrew is kept by `host` and let go after the submissions in flight.
fn structure(state: &mut State, device: &ID3D12Device, host: &HostList, dest: u64, size: u64) -> Option<u64> {
    if let Some(n) = state.structures.get(&dest)
        && n.size >= size
    {
        return Some(n.gpu);
    }
    let size = size.next_multiple_of(64 << 10);
    let made = buffer(device, size, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE)?;
    // SAFETY: a live buffer.
    let gpu = unsafe { made.GetGPUVirtualAddress() };
    STATS[7].fetch_add(size, Relaxed);
    if let Some(old) = state.structures.insert(dest, Native { buffer: made, size, gpu }) {
        STATS[7].fetch_sub(old.size, Relaxed);
        host.keep(&old.buffer);
        crate::host::retire_resource(old.buffer);
    }
    Some(gpu)
}

/// Scratch memory of at least `size` bytes (one, behind a barrier per build).
fn scratch(state: &mut State, device: &ID3D12Device, host: &HostList, size: u64) -> Option<(ID3D12Resource, u64)> {
    if let Some((b, s, gpu)) = &state.scratch
        && *s >= size
    {
        return Some((b.clone(), *gpu));
    }
    let size = size.next_power_of_two().max(16 << 20);
    let made = buffer(device, size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
    // SAFETY: a live buffer.
    let gpu = unsafe { made.GetGPUVirtualAddress() };
    if let Some((old, ..)) = state.scratch.replace((made.clone(), size, gpu)) {
        host.keep(&old);
        crate::host::retire_resource(old);
    }
    Some((made, gpu))
}

/// The address of the structure of ours the title's `at` names.
fn resolve(state: &State, mut at: u64) -> Option<u64> {
    for _ in 0..4 {
        if let Some(n) = state.structures.get(&at) {
            return Some(n.gpu);
        }
        at = *state.aliases.get(&at)?;
    }
    None
}

fn uav_barrier(list: &ID3D12GraphicsCommandList4) {
    let barrier = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }) },
    };
    // SAFETY: an open list; a barrier on all unordered access.
    unsafe { list.ResourceBarrier(&[barrier]) };
}

fn record(host: &HostList, builds: &[Build]) -> bool {
    let Some(h) = crate::host::host() else { return false };
    let (Ok(device), Ok(list)) = (h.device.cast::<ID3D12Device5>(), host.list.cast::<ID3D12GraphicsCommandList4>()) else {
        return false;
    };
    const PERFORM_UPDATE: u32 = 0x20;
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(State::default);
    let mut recorded = false;
    for build in builds {
        match build {
            Build::Bottom { dest, flags, geometries } => {
                let mut descs = Vec::with_capacity(geometries.len());
                let mut triangles = 0u64;
                let mut whole = true;
                for g in geometries {
                    if g.kind != 0 {
                        whole = false;
                        break;
                    }
                    let vertex_len = u64::from(g.vertex_count.saturating_sub(1)) * g.vertex_stride + bytes_of(g.vertex_format);
                    let Some(vertices) = host_address(host, g.vertex_start, vertex_len) else {
                        whole = false;
                        break;
                    };
                    let index_len = u64::from(g.index_count) * index_bytes(g.index_format);
                    let indices = if g.index_count > 0 && g.index_buffer != 0 {
                        match host_address(host, g.index_buffer, index_len) {
                            Some(a) => a,
                            None => {
                                whole = false;
                                break;
                            }
                        }
                    } else {
                        0
                    };
                    let transform = if g.transform != 0 {
                        match host_address(host, g.transform, 48) {
                            Some(a) => a,
                            None => {
                                whole = false;
                                break;
                            }
                        }
                    } else {
                        0
                    };
                    triangles += u64::from(if g.index_count > 0 { g.index_count } else { g.vertex_count } / 3);
                    descs.push(D3D12_RAYTRACING_GEOMETRY_DESC {
                        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
                        Flags: D3D12_RAYTRACING_GEOMETRY_FLAGS(g.flags as i32),
                        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                                Transform3x4: transform,
                                IndexFormat: if indices == 0 { DXGI_FORMAT_UNKNOWN } else { DXGI_FORMAT(g.index_format as i32) },
                                VertexFormat: DXGI_FORMAT(g.vertex_format as i32),
                                IndexCount: if indices == 0 { 0 } else { g.index_count },
                                VertexCount: g.vertex_count,
                                IndexBuffer: indices,
                                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: vertices, StrideInBytes: g.vertex_stride },
                            },
                        },
                    });
                }
                if !whole || descs.is_empty() {
                    STATS[2].fetch_add(1, Relaxed);
                    continue;
                }
                let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
                    Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
                    Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS((flags & 0x1f & !PERFORM_UPDATE) as i32),
                    NumDescs: descs.len() as u32,
                    DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
                    Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: descs.as_ptr() },
                };
                if build_one(state, &device, host, &list, *dest, &inputs) {
                    STATS[0].fetch_add(1, Relaxed);
                    STATS[3].fetch_add(triangles, Relaxed);
                    recorded = true;
                }
            }
            Build::Top { dest, flags, instances } => {
                // The bottom structures built in this list (or before) first.
                uav_barrier(&list);
                let mut kept: Vec<u8> = Vec::with_capacity(instances.len());
                for chunk in instances.chunks_exact(64) {
                    let at = u64::from_le_bytes(chunk[56..64].try_into().unwrap_or_default());
                    match resolve(state, at) {
                        Some(ours) => {
                            kept.extend_from_slice(&chunk[..56]);
                            kept.extend_from_slice(&ours.to_le_bytes());
                        }
                        None => {
                            STATS[5].fetch_add(1, Relaxed);
                        }
                    }
                }
                let n = (kept.len() / 64) as u32;
                let address = if n == 0 {
                    0
                } else {
                    let Some((gpu, data)) = host.scratch(kept.len() as u64) else {
                        STATS[6].fetch_add(1, Relaxed);
                        continue;
                    };
                    // SAFETY: scratch memory of the list of that many bytes.
                    unsafe { std::ptr::copy_nonoverlapping(kept.as_ptr(), data, kept.len()) };
                    gpu
                };
                let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
                    Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
                    Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS((flags & 0x1f & !PERFORM_UPDATE) as i32),
                    NumDescs: n,
                    DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
                    Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: address },
                };
                if build_one(state, &device, host, &list, *dest, &inputs) {
                    STATS[1].fetch_add(1, Relaxed);
                    STATS[4].fetch_add(u64::from(n), Relaxed);
                    recorded = true;
                }
            }
        }
    }
    if recorded {
        uav_barrier(&list);
    }
    drop(guard);
    say();
    recorded
}

/// One build into the structure of ours for `dest`.
fn build_one(
    state: &mut State,
    device: &ID3D12Device5,
    host: &HostList,
    list: &ID3D12GraphicsCommandList4,
    dest: u64,
    inputs: &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS,
) -> bool {
    let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
    // SAFETY: a description of live geometry descriptions.
    unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(inputs, &mut info) };
    if info.ResultDataMaxSizeInBytes == 0 {
        STATS[6].fetch_add(1, Relaxed);
        return false;
    }
    let plain: ID3D12Device = match device.cast() {
        Ok(d) => d,
        Err(_) => return false,
    };
    let (Some(target), Some((scratch_buffer, scratch_gpu))) =
        (structure(state, &plain, host, dest, info.ResultDataMaxSizeInBytes), scratch(state, &plain, host, info.ScratchDataSizeInBytes))
    else {
        STATS[6].fetch_add(1, Relaxed);
        return false;
    };
    let desc = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
        DestAccelerationStructureData: target,
        Inputs: *inputs,
        SourceAccelerationStructureData: 0,
        ScratchAccelerationStructureData: scratch_gpu,
    };
    // SAFETY: an open list; the structure, scratch and inputs are live.
    unsafe { list.BuildRaytracingAccelerationStructure(&desc, None) };
    host.keep(&scratch_buffer);
    // The scratch is used again by the next build.
    uav_barrier(list);
    true
}
