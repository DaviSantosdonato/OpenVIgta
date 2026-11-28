//! Inline ray tracing in our DXIL (local, native ray tracing, phase 2.1):
//! a compute program with a ray query that Microsoft's validator accepts.
//! One thread traces a ray from (0, 0, -1) along +z into the structure in
//! slot 0 of the view heap and stores the committed status and the hit
//! distance (as bits) to the raw buffer in slot 1.

use super::HostShader;
use super::bitcode::{Attr, Cast, Term};
use super::shader::Shader;
use crate::native::HwStage;

/// `RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH`.
pub(super) const SHADOW_FLAGS: u32 = 1 | 4;

pub(super) fn ray_query_program() -> HostShader {
    program(true)
}

/// `declared`: with the inline ray tracing flag (false: a broken program,
/// for the validator to refuse).
fn program(declared: bool) -> HostShader {
    let mut s = Shader::new(false);
    s.threads = Some([1, 1, 1]);
    let b = s.entry;
    let (zero, one) = (s.m.i32(0), s.m.i32(1));
    let scene = s.scene_handle(b, zero, false);
    // A raw buffer, writable (kind 11, unordered access).
    let out = s.heap_handle_at(b, one, false, false, (11 | 0x1000, 0), true);
    let query = s.ray_query(b, 0);
    let flags = s.m.i32(SHADOW_FLAGS);
    let mask = s.m.i32(0xFF);
    let f = |s: &mut Shader, x: f32| s.m.f32(x.to_bits());
    let ray = [f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, -1.0), f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, 1.0), f(&mut s, 100.0)];
    s.trace_ray_inline(b, query, scene, flags, mask, ray);
    // Opaque and ending at the first hit: one step commits it.
    s.ray_query_proceed(b, query);
    let status = s.ray_query_committed_status(b, query);
    let t = s.ray_query_committed_t(b, query);
    let i32t = s.t.i32;
    let t_bits = s.m.cast(b, Cast::Bitcast, t, i32t);
    let undef = s.m.undef(i32t);
    let void = s.t.void;
    let args = [out, zero, undef, status, t_bits, undef, undef, s.m.i8(0b11), s.m.i32(4)];
    s.op(b, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &args);
    s.m.terminate(b, Term::Ret);
    if !declared {
        s.flags &= !super::shader::flags::RAYTRACING_1_1;
    }
    HostShader {
        stage: HwStage::Cs,
        dxil: s.finish(),
        user_data: Vec::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
    }
}

#[test]
fn a_ray_query_validates() {
    let shader = ray_query_program();
    let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) else {
        eprintln!("no dxil.dll; skipped");
        return;
    };
    v.validate(&mut shader.dxil.clone()).unwrap();
}

/// The control: without the flag the same program is refused, so the
/// validator really looked at the ray query.
#[test]
fn a_ray_query_without_its_flag_is_refused() {
    let shader = program(false);
    let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) else {
        eprintln!("no dxil.dll; skipped");
        return;
    };
    let refused = v.validate(&mut shader.dxil.clone());
    assert!(refused.is_err(), "the validator accepted a ray query without RaytracingTier1_1");
    eprintln!("refused as it should be: {}", refused.unwrap_err().lines().next().unwrap_or(""));
}

/// On the card: the ray from (0, 0, -1) along +z hits a triangle around the
/// origin in the z = 0 plane at t = 1, and misses one placed beside it.
#[test]
fn a_ray_query_hits_and_misses_on_the_card() {
    use super::host::{Dispatch, Host, View};
    let _one = super::valu_tests::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let shader = ray_query_program();
    let Ok(host) = Host::new(false) else {
        eprintln!("no card; skipped");
        return;
    };
    let (root, pso) = host.compute_pipeline(&shader).expect("the pipeline");
    let mut run = |triangle: [f32; 9]| {
        let scene = [triangle];
        let views = [View::Scene(&scene), View::RawUav(4)];
        let out = host
            .dispatch(&root, &pso, &Dispatch { roots: Vec::new(), views: &views, samplers: &[], groups: [1, 1, 1] })
            .expect("a dispatch");
        (out[0][0], f32::from_bits(out[0][1]))
    };
    let hit = run([-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0]);
    let miss = run([5.0, 5.0, 0.0, 6.0, 5.0, 0.0, 5.0, 6.0, 0.0]);
    eprintln!("hit: status {} t {}; miss: status {} t {}", hit.0, hit.1, miss.0, miss.1);
    assert_eq!(hit, (1, 1.0), "a committed triangle at t = 1");
    assert_eq!(miss.0, 0, "nothing committed");
}

/// The native scene lookup (phase 2.2) for descriptor dwords `d0`, `d1`, with
/// the table in view slot 0 and the scenes after it: stores whether one was
/// found and the committed status of the ray traced into it (into scene 0
/// when none was).
fn lookup_program(d0: u32, d1: u32) -> HostShader {
    let mut s = Shader::new(false);
    s.threads = Some([1, 1, 1]);
    let b = s.entry;
    let (base, d0, d1) = (s.m.i32(0), s.m.i32(d0), s.m.i32(d1));
    let (found, scene) = s.native_scene(b, base, d0, d1);
    let out_slot = s.m.i32(3);
    let out = s.heap_handle_at(b, out_slot, false, false, (11 | 0x1000, 0), true);
    let query = s.ray_query(b, 0);
    let flags = s.m.i32(SHADOW_FLAGS);
    let mask = s.m.i32(0xFF);
    let f = |s: &mut Shader, x: f32| s.m.f32(x.to_bits());
    let ray = [f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, -1.0), f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, 0.0), f(&mut s, 1.0), f(&mut s, 100.0)];
    s.trace_ray_inline(b, query, scene, flags, mask, ray);
    s.ray_query_proceed(b, query);
    let status = s.ray_query_committed_status(b, query);
    let i32t = s.t.i32;
    let found = s.m.cast(b, Cast::ZExt, found, i32t);
    let (zero, undef, void) = (s.m.i32(0), s.m.undef(i32t), s.t.void);
    let args = [out, zero, undef, found, status, undef, undef, s.m.i8(0b11), s.m.i32(4)];
    s.op(b, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &args);
    s.m.terminate(b, Term::Ret);
    HostShader {
        stage: HwStage::Cs,
        dxil: s.finish(),
        user_data: Vec::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
    }
}

/// Scene A ([0x1000, 0x1010) in 256-byte units) holds a triangle in the
/// ray's path, scene B ([0x1_0000_2000, 0x1_0000_2010)) one beside it: a
/// descriptor inside A finds A and hits, one inside B finds B and misses,
/// and ones outside both (another high byte, A's end) find none. Bits of
/// dword 1 past its low byte are not the address's.
#[test]
fn the_native_scene_lookup_picks_by_title_range_on_the_card() {
    use super::host::{Dispatch, Host, Stride, View};
    let _one = super::valu_tests::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) {
        v.validate(&mut lookup_program(0x1005, 0).dxil.clone()).unwrap();
    }
    let Ok(host) = Host::new(false) else {
        eprintln!("no card; skipped");
        return;
    };
    let mut table = vec![0u32; 4 + 4 * super::NATIVE_SCENES as usize];
    table[0] = 2;
    table[4..8].copy_from_slice(&[0x1000, 0, 0x1010, 0]);
    table[8..12].copy_from_slice(&[0x2000, 1, 0x2010, 1]);
    let in_path = [[-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0f32]];
    let beside = [[5.0, 5.0, 0.0, 6.0, 5.0, 0.0, 5.0, 6.0, 0.0f32]];
    let mut run = |d0: u32, d1: u32| {
        let shader = lookup_program(d0, d1);
        let (root, pso) = host.compute_pipeline(&shader).expect("the pipeline");
        let views = [View::Buffer { data: &table, stride: Stride::Raw }, View::Scene(&in_path), View::Scene(&beside), View::RawUav(4)];
        let out = host
            .dispatch(&root, &pso, &Dispatch { roots: Vec::new(), views: &views, samplers: &[], groups: [1, 1, 1] })
            .expect("a dispatch");
        (out[0][0], out[0][1])
    };
    let a = run(0x1005, 0);
    let b = run(0x2003, 0xABCD_0001);
    let other_high_byte = run(0x2003, 0);
    let a_end = run(0x1010, 0);
    eprintln!("A {a:?}, B {b:?}, another high byte {other_high_byte:?}, A's end {a_end:?}");
    assert_eq!(a, (1, 1), "A found, the triangle hit");
    assert_eq!(b, (1, 0), "B found, nothing hit");
    assert_eq!(other_high_byte.0, 0, "none found");
    assert_eq!(a_end.0, 0, "the end is outside");
}
