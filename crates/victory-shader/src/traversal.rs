//! Ray-tracing traversal regions (local, native ray tracing, phase 2.3).
//!
//! The console's ray-walking programs walk AMD's structures in software: a
//! loop around `image_bvh_intersect_ray` (the node test), with a stack in
//! group memory, instance transforms read from the structure and a hit kept
//! in registers. A region is the outermost loop around a node test: one
//! entry (the IR gives every loop one), its ray as the first node test's
//! operands bring it in, the structure's descriptor likewise, and what the
//! loop leaves for the code after it. A region that only gives back a hit
//! and its distance (a shadow ray) can be one native ray query instead.
//!
//! Phase 2.4 does that for the regions [`KNOWN`] lists, with
//! `VICTORY_RT_NATIVE_TRACE=1`: a block in front of the region looks up the
//! host's own structure for the descriptor's address (phase 2.2) and, where
//! there is one, traces the ray there and goes on after the region with the
//! hit in the registers the region would have left it in. Where there is
//! none the region runs as before.

use std::collections::{HashMap, HashSet};

use crate::gfx10::{Fields, Operand};
use crate::ir::{self, EXEC, Program, Reg, Value};

/// A ray query in place of a traversal region ([`ir::Inst::native`]): what
/// its operands are, by register or as constants, and what it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeTrace {
    /// `RAY_FLAG_*`.
    pub flags: u32,
    pub origin: [Src; 3],
    pub direction: [Src; 3],
    /// The extent: hits from 0 up to it count.
    pub extent: Src,
    /// The structure descriptor's first two dwords (its address).
    pub base: [Src; 2],
    /// The lane mask of the lanes that trace (beyond EXEC).
    pub lanes: Option<Reg>,
    /// A register set to this value on a hit, else left as it was.
    pub hit: Option<(Reg, u32)>,
    /// A register set to the hit's distance on a hit, else left.
    pub distance: Option<Reg>,
    /// Every ray that finds a host structure hits (`VICTORY_RT_NATIVE_TRACE=2`).
    pub all_hit: bool,
}

/// An operand of [`NativeTrace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src {
    Reg(Reg),
    Const(u32),
}

/// What a known region gives back, and what traces it: checked by hand
/// against the console's code (the notes beside each).
struct Spec {
    /// The 16 digits of the container's hash.
    shader: &'static str,
    /// The region's header offset.
    header: usize,
    lanes: Option<Reg>,
    hit: Option<(Reg, u32)>,
    distance: Option<Reg>,
    flags: u32,
}

/// `RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH |
/// RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES`.
const SHADOW: u32 = 1 | 4 | 0x200;

/// The regions replaced.
// 559d9f0184e15fe3, 0x14a8: a shadow ray per lane of s22 (the lanes of s84
// with a structure to walk), node pointer and descriptor scalar (the whole
// wave walks together). A hit sets v17 to the hit's word (nonzero) and v15
// to its distance (0x1ec0); after the loop only "v17 != 0" (or the step
// count v24 past 0xfffe) and v15 are read (0x20b8). v24 stays at its 0 from
// before the loop. Every other register the loop writes is dead there,
// back to its value from before the loop (v20, v28, v59), or read after the
// loop only in lanes the loop did not run.
//
// The distant (sun) shadows' plain rays are the same function: after the loop
// only the hit word ("!= 0", bit 2) and the step count are read, the extent
// is a constant 20.0 and no distance is kept.
// e8c962358d862e3f (RTDistantShadowTraceLeakPlug32), 0x0908: lanes of s78,
// hit word v31 (0x1500 reads it and the count v32).
// afeea48bbb9913ad (…LeakPlugTemporalUpsample4X32), 0x0978: lanes of s62,
// hit word v33 (0x15b8 reads it and the count v35).
const KNOWN: &[Spec] = &[
    Spec {
        shader: "559d9f0184e15fe3",
        header: 0x14a8,
        lanes: Some(Reg::S(22)),
        hit: Some((Reg::V(17), 1)),
        distance: Some(Reg::V(15)),
        flags: SHADOW,
    },
    Spec { shader: "e8c962358d862e3f", header: 0x0908, lanes: Some(Reg::S(78)), hit: Some((Reg::V(31), 1)), distance: None, flags: SHADOW },
    Spec { shader: "afeea48bbb9913ad", header: 0x0978, lanes: Some(Reg::S(62)), hit: Some((Reg::V(33), 1)), distance: None, flags: SHADOW },
];

/// `VICTORY_RT_NATIVE_TRACE` (local): 1, the known regions are replaced;
/// 2, likewise, and every ray that finds a host structure counts as a hit (a
/// check that the native path runs: its shadows go black); 0 or unset, none.
pub fn native_trace_mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_RT_NATIVE_TRACE").as_deref().map(str::trim) {
        Ok("1") => 1,
        Ok("2") => 2,
        _ => 0,
    })
}

/// What the translation of the container of hash `shader` (16 digits)
/// depends on beyond the translator's own switches: for the cache key of
/// the programs whose regions [`replaced`] would replace. None for others.
pub fn translation_key(shader: &str) -> Option<Vec<u8>> {
    let spec = KNOWN.iter().find(|k| k.shader == shader.to_ascii_lowercase())?;
    let mode = native_trace_mode();
    (mode != 0).then(|| format!("native trace {mode} flags {:#x} v2 counted", flags(spec)).into_bytes())
}

thread_local! {
    /// The hash of the container being translated ([`with_shader`]).
    static SHADER: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// What [`replaced`] did, for the caller to log.
    static NOTES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` (a translation) as the container of hash `shader` (16 digits):
/// its result and what was done to its traversal regions.
pub fn with_shader<R>(shader: &str, f: impl FnOnce() -> R) -> (R, Vec<String>) {
    SHADER.with(|s| *s.borrow_mut() = Some(shader.to_ascii_lowercase()));
    NOTES.with(|n| n.borrow_mut().clear());
    let r = f();
    SHADER.with(|s| *s.borrow_mut() = None);
    (r, NOTES.with(|n| std::mem::take(&mut *n.borrow_mut())))
}

/// Notes what [`replaced`] did or why it did not.
pub(crate) fn note(line: String) {
    NOTES.with(|n| n.borrow_mut().push(line));
}

/// `p` with the known regions of the container being translated replaced
/// ([`KNOWN`], [`with_shader`]); None when none is.
pub(crate) fn replaced(p: &Program) -> Option<Program> {
    if native_trace_mode() == 0 {
        return None;
    }
    let shader = SHADER.with(|s| s.borrow().clone())?;
    let mut out: Option<Program> = None;
    for spec in KNOWN.iter().filter(|k| k.shader == shader) {
        let now = out.as_ref().unwrap_or(p);
        match replace(now, spec) {
            Ok(q) => {
                note(format!("native trace: {shader} region {:#x} replaced", spec.header));
                out = Some(q);
            }
            Err(why) => note(format!("native trace: {shader} region {:#x} kept: {why}", spec.header)),
        }
    }
    out
}

/// The flags of a replaced region's ray (`VICTORY_RT_NATIVE_FLAGS`, the
/// spec's by default).
fn flags(spec: &Spec) -> u32 {
    std::env::var("VICTORY_RT_NATIVE_FLAGS")
        .ok()
        .and_then(|v| {
            let v = v.trim();
            match v.strip_prefix("0x") {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => v.parse().ok(),
            }
        })
        .unwrap_or(spec.flags)
}

/// One region replaced: see the module.
fn replace(p: &Program, spec: &Spec) -> Result<Program, String> {
    let all = regions(p);
    let r = all.iter().find(|r| r.offset == spec.header).ok_or("no such region")?;
    if r.textures {
        return Err("it reads textures".into());
    }
    let regs = registers(p);
    let src = |x: &(Reg, Option<Known>)| -> Result<Src, String> {
        match x.1 {
            Some(Known::Const(c)) => Ok(Src::Const(c)),
            Some(Known::Value(v)) => regs.get(&v).map(|&r| Src::Reg(r)).ok_or_else(|| format!("{:?} has no register", x.0)),
            None => Err(format!("{:?} is not known as the region is entered", x.0)),
        }
    };
    // node pointer (one or two dwords), extent, origin, direction, inverse.
    let at = match r.ray.len() {
        11 => 1,
        12 => 2,
        n => return Err(format!("{n} ray operands")),
    };
    let ray: Vec<Src> = r.ray[at..at + 7].iter().map(src).collect::<Result<_, _>>()?;
    let base: Vec<Src> = r.descriptor.get(..2).ok_or("no descriptor")?.iter().map(src).collect::<Result<_, _>>()?;
    let native = NativeTrace {
        flags: flags(spec),
        origin: [ray[1], ray[2], ray[3]],
        direction: [ray[4], ray[5], ray[6]],
        extent: ray[0],
        base: [base[0], base[1]],
        lanes: spec.lanes,
        hit: spec.hit,
        distance: spec.distance,
        all_hit: native_trace_mode() == 2,
    };
    // Where the region's ways out meet: past blocks that only branch on.
    let body: HashSet<usize> = r.blocks.iter().copied().collect();
    let only_branches = |b: usize| p.blocks[b].insts.iter().all(|i| matches!(i.name(), "s_branch" | "s_nop"));
    let mut join: Option<usize> = None;
    for &(_, mut t) in &r.exits {
        let mut steps = 0;
        while only_branches(t) && steps < 8 {
            let ir::Exit::Jump(next) = p.blocks[t].exit else { break };
            t = next;
            steps += 1;
        }
        match join {
            None => join = Some(t),
            Some(j) if j == t => {}
            Some(_) => return Err("its ways out do not meet".into()),
        }
    }
    let join = join.ok_or("no way out")?;
    let entries: Vec<usize> = p.blocks[r.header].preds.iter().copied().filter(|q| !body.contains(q)).collect();
    // The ray query: a vector instruction that reads its operands, EXEC (for
    // its guard), the lane mask and the old values of what it writes, and
    // writes those and SCC ("found"); then the branch on SCC.
    let mut trace = ir::single(0x7E00_0000, p.blocks[r.header].offset, p.wave64, p.vgprs).map_err(|e| e.to_string())?;
    let mut reads: Vec<Reg> = vec![Reg::S(EXEC)];
    if p.wave64 {
        return Err("a wave64 program".into());
    }
    for s in native.origin.iter().chain(&native.direction).chain([&native.extent]).chain(&native.base) {
        if let Src::Reg(r) = *s {
            reads.push(r);
        }
    }
    reads.extend(native.lanes);
    let mut writes: Vec<Reg> = vec![Reg::Scc];
    writes.extend(native.hit.map(|h| h.0));
    writes.extend(native.distance);
    for &w in &writes {
        if matches!(w, Reg::V(_)) {
            reads.push(w);
        }
    }
    reads.sort();
    reads.dedup();
    trace.reads = reads.into_iter().map(|r| (r, Value(u32::MAX))).collect();
    trace.writes = writes.into_iter().map(|r| (r, Value(u32::MAX))).collect();
    trace.native = Some(Box::new(native));
    let branch = ir::single(0xBF85_0000, p.blocks[r.header].offset, p.wave64, p.vgprs).map_err(|e| e.to_string())?;
    ir::enter_through(p, r.header, &entries, vec![trace, branch], join).map_err(|e| e.to_string())
}

/// The register each value is of.
fn registers(p: &Program) -> HashMap<Value, Reg> {
    let mut m = HashMap::new();
    for &(r, v) in &p.inputs {
        m.insert(v, r);
    }
    for block in &p.blocks {
        for phi in &block.phis {
            m.insert(phi.value, phi.reg);
        }
        for inst in &block.insts {
            for &(r, v) in &inst.writes {
                m.insert(v, r);
            }
        }
    }
    m
}

/// An operand as the region is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// A value defined before the region.
    Value(Value),
    /// A constant the region sets.
    Const(u32),
}

/// A traversal region of a program.
#[derive(Debug, Clone)]
pub struct Region {
    /// The loop header: the block the region is entered at.
    pub header: usize,
    /// Byte offset of the header's first instruction.
    pub offset: usize,
    /// Every block of the loop.
    pub blocks: Vec<usize>,
    /// The node tests in it, (block, instruction).
    pub tests: Vec<(usize, usize)>,
    /// The first node test's operands as they come into the region: node
    /// pointer, extent, origin x y z, direction x y z, inverse direction
    /// x y z (the 64-bit form has two node pointer dwords first). None where
    /// the loop computes the operand itself.
    pub ray: Vec<(Reg, Option<Known>)>,
    /// The first node test's structure descriptor (four dwords), likewise.
    pub descriptor: Vec<(Reg, Option<Known>)>,
    /// What the code after the region reads of what the region defined.
    pub outputs: Vec<(Reg, Value)>,
    /// Whether the region reads textures (alpha-tested hits).
    pub textures: bool,
    /// The edges leaving it: (block inside, block outside).
    pub exits: Vec<(usize, usize)>,
}

/// Where a value is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Def {
    Input,
    Phi(usize, usize),
    Inst(usize, usize),
}

fn defs(p: &Program) -> HashMap<Value, Def> {
    let mut d = HashMap::new();
    for &(_, v) in &p.inputs {
        d.insert(v, Def::Input);
    }
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, phi) in block.phis.iter().enumerate() {
            d.insert(phi.value, Def::Phi(b, i));
        }
        for (i, inst) in block.insts.iter().enumerate() {
            for &(_, v) in &inst.writes {
                d.insert(v, Def::Inst(b, i));
            }
        }
    }
    d
}

/// An inline constant's or literal's bits.
fn constant(o: &Operand) -> Option<u32> {
    Some(match *o {
        Operand::Literal(x) => x,
        Operand::Const(c @ 128..=192) => u32::from(c - 128),
        Operand::Const(c @ 193..=208) => (-i32::from(c - 192)) as u32,
        Operand::Const(c @ 240..=247) => [0.5f32, -0.5, 1.0, -1.0, 2.0, -2.0, 4.0, -4.0][usize::from(c - 240)].to_bits(),
        Operand::Const(248) => 0x3E22_F983,
        _ => return None,
    })
}

/// Immediate-dominator sets, iteratively: `dom[b]` holds every block that
/// dominates `b`.
fn dominators(p: &Program) -> Vec<HashSet<usize>> {
    let n = p.blocks.len();
    let all: HashSet<usize> = (0..n).collect();
    let mut dom: Vec<HashSet<usize>> = (0..n).map(|b| if b == 0 { HashSet::from([0]) } else { all.clone() }).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for b in 1..n {
            let preds = &p.blocks[b].preds;
            let mut new: Option<HashSet<usize>> = None;
            for &q in preds {
                new = Some(match new {
                    None => dom[q].clone(),
                    Some(s) => s.intersection(&dom[q]).copied().collect(),
                });
            }
            let mut new = new.unwrap_or_default();
            new.insert(b);
            if new != dom[b] {
                dom[b] = new;
                changed = true;
            }
        }
    }
    dom
}

/// The natural loops, by header: every block of each.
fn loops(p: &Program) -> HashMap<usize, HashSet<usize>> {
    let dom = dominators(p);
    let mut by_header: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (u, block) in p.blocks.iter().enumerate() {
        for h in block.exit.successors() {
            if !dom[u].contains(&h) {
                continue;
            }
            // Back edge u -> h: what reaches u without passing h.
            let body = by_header.entry(h).or_insert_with(|| HashSet::from([h]));
            let mut stack = vec![u];
            while let Some(x) = stack.pop() {
                if body.insert(x) {
                    stack.extend(p.blocks[x].preds.iter().copied());
                }
            }
        }
    }
    by_header
}

fn is_test(name: &str) -> bool {
    name.starts_with("image_bvh")
}

/// What [`regions`] looks operands up in.
struct At<'a> {
    p: &'a Program,
    defs: &'a HashMap<Value, Def>,
    body: &'a HashSet<usize>,
    header: usize,
    dom: &'a [HashSet<usize>],
}

/// The traversal regions of `p`, in code order.
pub fn regions(p: &Program) -> Vec<Region> {
    let doms = dominators(p);
    let loops = loops(p);
    let defs = defs(p);
    let mut out: Vec<Region> = Vec::new();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            if !is_test(inst.name()) {
                continue;
            }
            // The outermost loop around it.
            let Some((&header, body)) = loops.iter().filter(|(_, body)| body.contains(&b)).max_by_key(|(_, body)| body.len()) else {
                continue;
            };
            if let Some(r) = out.iter_mut().find(|r| r.header == header) {
                r.tests.push((b, i));
                continue;
            }
            let mut blocks: Vec<usize> = body.iter().copied().collect();
            blocks.sort_unstable();
            out.push(Region {
                header,
                offset: p.blocks[header].offset,
                blocks,
                tests: vec![(b, i)],
                ray: Vec::new(),
                descriptor: Vec::new(),
                outputs: Vec::new(),
                textures: false,
                exits: Vec::new(),
            });
        }
    }
    for r in &mut out {
        r.tests.sort_by_key(|&(b, i)| (p.blocks[b].offset, i));
        let body: HashSet<usize> = r.blocks.iter().copied().collect();
        // A value as the region is entered: an outside definition, a constant
        // or copy the region makes before its first node test, or a phi's
        // argument along the first iteration (the header's from outside, an
        // inner block's from its forward predecessors when they agree).
        fn entering(v: Value, at: &At, seen: &mut HashSet<Value>) -> Option<Known> {
            let (p, body) = (at.p, at.body);
            match *at.defs.get(&v)? {
                Def::Input => Some(Known::Value(v)),
                Def::Inst(b, _) | Def::Phi(b, _) if !body.contains(&b) => Some(Known::Value(v)),
                Def::Inst(b, i) => {
                    let inst = &p.blocks[b].insts[i];
                    let src = match &inst.fields {
                        Fields::Sop { src, .. } if src.len() == 1 => &src[0],
                        Fields::Valu(valu)
                            if valu.src.len() == 1
                                && valu.neg | valu.abs == 0
                                && !valu.clamp
                                && valu.omod == 0
                                && valu.sdwa.is_none()
                                && valu.dpp.is_none() =>
                        {
                            &valu.src[0]
                        }
                        _ => return None,
                    };
                    match (inst.name(), src) {
                        ("s_mov_b32" | "v_mov_b32", Operand::Scalar { code, dwords: 1 }) => entering(inst.read(Reg::S(*code))?, at, seen),
                        ("v_mov_b32", Operand::Vector { reg, dwords: 1 }) => entering(inst.read(Reg::V(*reg))?, at, seen),
                        ("s_mov_b32" | "v_mov_b32", o) => constant(o).map(Known::Const),
                        ("s_brev_b32", o) => constant(o).map(|x| Known::Const(x.reverse_bits())),
                        ("s_not_b32", o) => constant(o).map(|x| Known::Const(!x)),
                        _ => None,
                    }
                }
                Def::Phi(b, k) => {
                    if !seen.insert(v) {
                        return None;
                    }
                    let block = &p.blocks[b];
                    let mut found: Option<Known> = None;
                    for (i, &q) in block.preds.iter().enumerate() {
                        let first = if b == at.header { !body.contains(&q) } else { !at.dom[q].contains(&b) };
                        if !first {
                            continue;
                        }
                        let x = entering(block.phis[k].args[i], at, seen)?;
                        match found {
                            None => found = Some(x),
                            Some(y) if y == x => {}
                            Some(_) => return None,
                        }
                    }
                    found
                }
            }
        }
        let at = At { p, defs: &defs, body: &body, header: r.header, dom: &doms };
        let entering = |v: Value| entering(v, &at, &mut HashSet::new());
        let (tb, ti) = r.tests[0];
        let test = &p.blocks[tb].insts[ti];
        if let Fields::Image { addr, rsrc, .. } = &test.fields {
            for a in addr {
                if let Operand::Vector { reg, dwords } = *a {
                    for k in 0..dwords {
                        let reg = Reg::V(reg + k);
                        r.ray.push((reg, test.read(reg).and_then(entering)));
                    }
                }
            }
            if let Operand::Scalar { code, dwords } = *rsrc {
                for k in 0..dwords {
                    let reg = Reg::S(code + k);
                    r.descriptor.push((reg, test.read(reg).and_then(entering)));
                }
            }
        }
        let inside = |v: &Value| match defs.get(v) {
            Some(Def::Phi(b, _)) | Some(Def::Inst(b, _)) => body.contains(b),
            _ => false,
        };
        let mut outputs: Vec<(Reg, Value)> = Vec::new();
        for (b, block) in p.blocks.iter().enumerate() {
            if body.contains(&b) {
                continue;
            }
            // (A value may pass blocks outside before a phi takes it.)
            for phi in &block.phis {
                for &v in &phi.args {
                    if inside(&v) && !outputs.contains(&(phi.reg, v)) {
                        outputs.push((phi.reg, v));
                    }
                }
            }
            for inst in &block.insts {
                for &(reg, v) in &inst.reads {
                    if inside(&v) && !outputs.contains(&(reg, v)) {
                        outputs.push((reg, v));
                    }
                }
            }
        }
        r.outputs = outputs;
        for &b in &r.blocks {
            for q in p.blocks[b].exit.successors() {
                if !body.contains(&q) {
                    r.exits.push((b, q));
                }
            }
        }
        r.textures = r.blocks.iter().any(|&b| {
            p.blocks[b].insts.iter().any(|inst| {
                let n = inst.name();
                (n.starts_with("image_sample") || n.starts_with("image_load") || n.starts_with("image_gather")) && !is_test(n)
            })
        });
    }
    out.sort_by_key(|r| r.offset);
    out
}

/// One line per region, for `victory shader-info` with
/// `VICTORY_TRAVERSAL_REPORT=1`.
pub fn report(p: &Program) -> Vec<String> {
    let reg = |r: &Reg| match r {
        Reg::V(n) => format!("v{n}"),
        Reg::S(EXEC) => "exec".into(),
        Reg::S(n) => format!("s{n}"),
        Reg::Scc => "scc".into(),
    };
    regions(p)
        .iter()
        .map(|r| {
            let known = |l: &[(Reg, Option<Known>)]| l.iter().filter(|x| x.1.is_some()).count();
            let shown = |l: &[(Reg, Option<Known>)]| {
                l.iter()
                    .map(|x| match x.1 {
                        Some(Known::Const(c)) => format!("{}={c:#x}", reg(&x.0)),
                        Some(_) => reg(&x.0),
                        None => format!("{}?", reg(&x.0)),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mut out: Vec<String> = r.outputs.iter().map(|x| reg(&x.0)).collect();
            out.sort();
            out.dedup();
            format!(
                "    traversal region at {:#06x}: {} blocks, {} node tests; ray {}/{} known as it enters ({}); descriptor {}/{} ({}); outputs {} ({}); textures {}",
                r.offset,
                r.blocks.len(),
                r.tests.len(),
                known(&r.ray),
                r.ray.len(),
                shown(&r.ray),
                known(&r.descriptor),
                r.descriptor.len(),
                shown(&r.descriptor),
                out.len(),
                out.join(" "),
                if r.textures { "yes" } else { "no" },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::dxbc::{Container, FourCC};

    /// A tool: with `VICTORY_RT_NATIVE_TRACE=1`, each container of
    /// `VICTORY_TRAVERSAL_DIR` translated as its hash (the file's name):
    /// what happened to its known regions, and whether Microsoft's
    /// validator takes the result.
    #[test]
    #[ignore = "a tool: VICTORY_TRAVERSAL_DIR=<folder>, VICTORY_RT_NATIVE_TRACE=1"]
    fn replace_folder() {
        let Some(dir) = std::env::var_os("VICTORY_TRAVERSAL_DIR") else { return };
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| Some(e.ok()?.path())).collect();
        files.sort();
        let mut validator = crate::emit::validator::Validator::load(crate::emit::validator::Validator::default_path().as_deref()).ok();
        for file in files {
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            let bytes = std::fs::read(&file).unwrap();
            let (r, notes) = super::with_shader(&name, || crate::emit::translate(&bytes));
            let what = match &r {
                Ok(shader) => format!("{} bytes of DXIL", shader.dxil.len()),
                Err(e) => format!("not translated: {e}"),
            };
            println!("{name}: {what}");
            for n in notes {
                println!("    {n}");
            }
            if let (Ok(shader), Some(v)) = (r, validator.as_mut()) {
                match v.validate(&mut shader.dxil.clone()) {
                    Ok(()) => println!("    validated"),
                    Err(e) => println!("    refused: {}", e.lines().take(4).collect::<Vec<_>>().join(" | ")),
                }
                if let Ok(out) = std::env::var("VICTORY_TRAVERSAL_OUT") {
                    std::fs::write(format!("{out}/{name}.dxil"), &shader.dxil).unwrap();
                }
            }
        }
    }

    /// A tool: `VICTORY_TRAVERSAL_DIR=<folder>` of `<hash>.bin` containers
    /// (`victory shader-info` with `VICTORY_SHADER_ONLY` and
    /// `VICTORY_SHADER_SAVE`): each one's regions, with their exits.
    #[test]
    #[ignore = "a tool: VICTORY_TRAVERSAL_DIR=<folder>"]
    fn report_folder() {
        let Some(dir) = std::env::var_os("VICTORY_TRAVERSAL_DIR") else { return };
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| Some(e.ok()?.path())).collect();
        files.sort();
        for file in files {
            let bytes = std::fs::read(&file).unwrap();
            let Ok(c) = Container::parse(&bytes) else { continue };
            let Some(part) = c.part(FourCC::DXIL).or(c.part(FourCC::ACCC)) else { continue };
            for n in crate::native::native_programs(part.data).unwrap_or_default() {
                let p = crate::ir::build(&n.code, n.wave64, n.vgprs).unwrap();
                println!("{}", file.file_stem().unwrap().to_string_lossy());
                for line in super::report(&p) {
                    println!("{line}");
                }
                let detail = std::env::var("VICTORY_TRAVERSAL_DETAIL").ok();
                let name = file.file_stem().unwrap().to_string_lossy().to_string();
                for r in super::regions(&p) {
                    let exits: Vec<String> = r.exits.iter().map(|&(a, b)| format!("{:#x}->{:#x}", p.blocks[a].offset, p.blocks[b].offset)).collect();
                    println!("      exits: {}", exits.join(" "));
                    if !detail.as_deref().is_some_and(|d| name.starts_with(d)) {
                        continue;
                    }
                    // Each output: where the region defines it, where it is read.
                    for &(reg, v) in &r.outputs {
                        let mut def = String::new();
                        let mut uses = Vec::new();
                        for block in &p.blocks {
                            for phi in &block.phis {
                                if phi.value == v {
                                    def = format!("phi@{:#x}", block.offset);
                                }
                                if phi.args.contains(&v) {
                                    uses.push(format!("phi@{:#x}", block.offset));
                                }
                            }
                            for inst in &block.insts {
                                if inst.write(reg) == Some(v) {
                                    def = format!("{}@{:#x}", inst.name(), inst.machine.offset);
                                }
                                if inst.reads.contains(&(reg, v)) {
                                    uses.push(format!("{}@{:#x}", inst.name(), inst.machine.offset));
                                }
                            }
                        }
                        uses.truncate(6);
                        println!("        {reg:?} {v:?} defined {def}, read {}", uses.join(" "));
                    }
                }
            }
        }
    }
}
