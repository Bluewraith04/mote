//! Unrolls a counting loop whose bounds are constants, so that what depends on the counter can fold.
//!
//! The loop is peeled: the copies follow one another and the last one jumps back to the original loop, so the result is right for any count and the count only says how many copies are worth making.

use std::collections::HashMap;

use mote_semantics::BinaryOp;

use super::cfg::targets_mut;
use crate::ir::{Block, BlockId, Const, Function, Op, Operand, RegId, Terminator};
use crate::uses::writes;

/// The most iterations a loop has and is still unrolled.
const MAX_TRIPS: i128 = 16;

/// The most instructions the copies of a loop add up to.
const MAX_INSTS: usize = 256;

/// The most blocks a loop body has and is still unrolled.
const MAX_LOOP_BLOCKS: usize = 8;

/// A function with at least this many instructions is not grown further by unrolling.
const MAX_FUNC_INSTS: usize = 2048;

/// What `find` says about a loop worth peeling.
struct Plan {
    header: BlockId,
    before: BlockId,
    blocks: Vec<BlockId>,
    copies: usize,
}

/// Peels one loop of the shape `i = s; while i < K { …; i = i + 1 }`; true when it did.
pub(super) fn run(function: &mut Function) -> bool {
    let total_insts: usize = function.blocks.iter().map(|(_, block)| block.insts.len()).sum();
    if total_insts >= MAX_FUNC_INSTS {
        return false;
    }
    let count = function.blocks.len();
    let ids: Vec<BlockId> = function.blocks.iter().map(|(id, _)| id).collect();
    let mut succs: Vec<Vec<BlockId>> = vec![Vec::new(); count];
    let mut preds: Vec<Vec<BlockId>> = vec![Vec::new(); count];
    for &id in &ids {
        for target in function.blocks[id].term.targets() {
            succs[id.index()].push(target);
            preds[target.index()].push(id);
        }
    }
    for &header in &ids {
        if preds[header.index()].len() < 2 {
            continue;
        }
        if let Some(plan) = find(function, &succs, &preds, header, total_insts) {
            peel(function, &plan);
            return true;
        }
    }
    false
}

/// The blocks a walk along `edges` from `start` reaches, `start` included.
fn reached(edges: &[Vec<BlockId>], start: BlockId, count: usize) -> Vec<bool> {
    let mut seen = vec![false; count];
    seen[start.index()] = true;
    let mut work = vec![start];
    while let Some(block) = work.pop() {
        for &next in &edges[block.index()] {
            if !seen[next.index()] {
                seen[next.index()] = true;
                work.push(next);
            }
        }
    }
    seen
}

fn find(function: &Function, succs: &[Vec<BlockId>], preds: &[Vec<BlockId>], header: BlockId, total_insts: usize) -> Option<Plan> {
    let head = &function.blocks[header];
    let [test] = &head.insts[..] else { return None };
    let (Some(condition), Op::Binary { op: BinaryOp::Lt, left: Operand::Reg(counter), right: Operand::Const(Const::Int(limit)) }) = (test.dest, &test.op) else { return None };
    let Terminator::Branch { condition: Operand::Reg(tested), then: body, otherwise: exit } = head.term else { return None };
    if tested != condition || condition == *counter || function.regs[*counter].cell || body == header {
        return None;
    }
    let count = function.blocks.len();
    let from_header = reached(succs, header, count);
    let to_header = reached(preds, header, count);
    let mut in_loop = vec![false; count];
    let mut blocks = Vec::new();
    for (id, _) in function.blocks.iter() {
        let idx = id.index();
        if from_header[idx] && to_header[idx] {
            in_loop[idx] = true;
            blocks.push(id);
        }
    }
    if blocks.len() > MAX_LOOP_BLOCKS || !in_loop[body.index()] || in_loop[exit.index()] {
        return None;
    }
    let entering: Vec<BlockId> = preds[header.index()].iter().copied().filter(|block| !in_loop[block.index()]).collect();
    let [before] = entering[..] else { return None };
    if function.blocks[before].term != Terminator::Jump(header) || blocks.iter().any(|&block| block != header && preds[block.index()].iter().any(|from| !in_loop[from.index()])) {
        return None;
    }
    let insts = || blocks.iter().flat_map(|&block| function.blocks[block].insts.iter());
    if insts().any(|inst| matches!(inst.op, Op::Defer { .. } | Op::Undefer | Op::ScopeBegin | Op::ScopeEnd(_) | Op::Yield(_) | Op::FrameLoad(_) | Op::FrameStore { .. })) {
        return None;
    }
    let steps = insts().filter(|inst| writes(inst).any(|reg| reg == *counter)).collect::<Vec<_>>();
    let [step] = steps[..] else { return None };
    if !matches!((step.dest, &step.op), (Some(dest), Op::Binary { op: BinaryOp::Add, left: Operand::Reg(left), right: Operand::Const(Const::Int(1)) }) if dest == *counter && left == counter) {
        return None;
    }
    let trips = (*limit - starts_at(function, before, *counter)?).max(0);
    let copies = trips as usize + 1;
    let added = copies * insts().count();
    (trips <= MAX_TRIPS && added <= MAX_INSTS && total_insts + added <= MAX_FUNC_INSTS).then_some(Plan { header, before, blocks, copies })
}

/// The constant the block last sets the counter to.
fn starts_at(function: &Function, block: BlockId, counter: RegId) -> Option<i128> {
    let last = function.blocks[block].insts.iter().rev().find(|inst| writes(inst).any(|reg| reg == counter))?;
    match (last.dest, &last.op) {
        (Some(dest), Op::Copy(Operand::Const(Const::Int(start)))) if dest == counter => Some(*start),
        _ => None,
    }
}

/// Puts `plan.copies` copies of the loop before it, each jumping to the next and the last to the loop itself.
fn peel(function: &mut Function, plan: &Plan) {
    let placed: Vec<HashMap<BlockId, BlockId>> = (0..plan.copies).map(|_| plan.blocks.iter().map(|&block| (block, function.blocks.alloc(Block { insts: Vec::new(), term: Terminator::Unreachable }))).collect()).collect();
    for (round, names) in placed.iter().enumerate() {
        for &block in &plan.blocks {
            let mut copy = function.blocks[block].clone();
            for target in targets_mut(&mut copy.term) {
                *target = if *target == plan.header {
                    placed.get(round + 1).map_or(plan.header, |next| next[&plan.header])
                } else {
                    names.get(target).copied().unwrap_or(*target)
                };
            }
            function.blocks[names[&block]] = copy;
        }
    }
    function.blocks[plan.before].term = Terminator::Jump(placed[0][&plan.header]);
}
