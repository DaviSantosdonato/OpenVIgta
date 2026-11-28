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
