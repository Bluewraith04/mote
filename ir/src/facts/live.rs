//! Liveness: a register is live where a read of it can follow before a write.

use crate::ir::{Block, Function, RegId, Terminator};
use crate::uses::{reads, terminator_reads, writes};

/// The registers a block ends by reading: the terminator's, and at a `Return` the `var` parameters that go back.
pub(crate) fn ends_with(function: &Function, term: &Terminator) -> Vec<RegId> {
    let mut regs = terminator_reads(term);
    if matches!(term, Terminator::Return(_)) {
        regs.extend(function.out_params.iter().map(|&position| function.params[position]));
    }
    regs
}

/// Sets `reg` in packed bitset `bits`.
#[inline]
pub(crate) fn set_bit(bits: &mut [u64], reg: RegId) {
    let idx = reg.index();
    bits[idx >> 6] |= 1u64 << (idx & 63);
}

/// Clears `reg` in packed bitset `bits`.
#[inline]
pub(crate) fn clear_bit(bits: &mut [u64], reg: RegId) {
    let idx = reg.index();
    bits[idx >> 6] &= !(1u64 << (idx & 63));
}

/// Whether `reg` is set in packed bitset `bits`.
#[inline]
pub(crate) fn get_bit(bits: &[u64], reg: RegId) -> bool {
    let idx = reg.index();
    (bits[idx >> 6] & (1u64 << (idx & 63))) != 0
}

/// Adds each register of `regs` that is not live to `into`, once.
fn take(live: &[u64], regs: &[RegId], into: &mut Vec<RegId>) {
    for &reg in regs {
        if !get_bit(live, reg) && !into.contains(&reg) {
            into.push(reg);
        }
    }
}

/// Fills `out` with the registers live after the last instruction of `block`.
pub(crate) fn live_out_bits(block: &Block, live_in: &[Vec<u64>], words: usize, out: &mut [u64]) {
    out[..words].fill(0);
    for target in block.term.targets() {
        let src = &live_in[target.index()];
        for w in 0..words {
            out[w] |= src[w];
        }
    }
}

/// Per block: the packed bitset of registers live on entry, plus `words` per block.
pub(crate) fn live_in_bits(function: &Function) -> (Vec<Vec<u64>>, usize) {
    let words = function.regs.len().div_ceil(64);
    let blocks = function.blocks.as_slice();
    let mut gen_sets: Vec<Vec<u64>> = vec![vec![0; words]; blocks.len()];
    let mut kill_sets: Vec<Vec<u64>> = vec![vec![0; words]; blocks.len()];
    for (index, block) in blocks.iter().enumerate() {
        let uses = &mut gen_sets[index];
        let kill = &mut kill_sets[index];
        for inst in &block.insts {
            for reg in reads(&inst.op) {
                if !get_bit(kill, reg) {
                    set_bit(uses, reg);
                }
            }
            for reg in writes(inst) {
                set_bit(kill, reg);
            }
        }
        for reg in ends_with(function, &block.term) {
            if !get_bit(kill, reg) {
                set_bit(uses, reg);
            }
        }
    }
    let mut live_in: Vec<Vec<u64>> = gen_sets.clone();
    let mut out_buf = vec![0u64; words];
    let mut changed = true;
    while changed {
        changed = false;
        for (index, block) in blocks.iter().enumerate().rev() {
            live_out_bits(block, &live_in, words, &mut out_buf);
            let uses = &gen_sets[index];
            let kill = &kill_sets[index];
            let cur = &mut live_in[index];
            for w in 0..words {
                let next = uses[w] | (out_buf[w] & !kill[w]);
                if next != cur[w] {
                    cur[w] = next;
                    changed = true;
                }
            }
        }
    }
    (live_in, words)
}

/// Per block and instruction: the registers live right after it.
pub(crate) fn live_after(function: &Function) -> Vec<Vec<Vec<RegId>>> {
    let (live_in, words) = live_in_bits(function);
    let mut live = vec![0u64; words];
    function
        .blocks
        .as_slice()
        .iter()
        .map(|block| {
            live_out_bits(block, &live_in, words, &mut live);
            for reg in ends_with(function, &block.term) {
                set_bit(&mut live, reg);
            }
            let mut after: Vec<Vec<RegId>> = vec![Vec::new(); block.insts.len()];
            for (at, inst) in block.insts.iter().enumerate().rev() {
                after[at] = function.regs.iter().filter(|(id, _)| get_bit(&live, *id)).map(|(id, _)| id).collect();
                for reg in writes(inst) {
                    clear_bit(&mut live, reg);
                }
                for reg in reads(&inst.op) {
                    set_bit(&mut live, reg);
                }
            }
            after
        })
        .collect()
}

/// Per block, per instruction and then the terminator: the registers read there for the last time.
pub(super) fn last_uses(function: &Function) -> Vec<Vec<Vec<RegId>>> {
    let (live_in, words) = live_in_bits(function);
    let mut live = vec![0u64; words];
    function
        .blocks
        .as_slice()
        .iter()
        .map(|block| {
            live_out_bits(block, &live_in, words, &mut live);
            let mut lasts: Vec<Vec<RegId>> = vec![Vec::new(); block.insts.len() + 1];
            let end = ends_with(function, &block.term);
            take(&live, &end, &mut lasts[block.insts.len()]);
            for reg in end {
                set_bit(&mut live, reg);
            }
            for (at, inst) in block.insts.iter().enumerate().rev() {
                for reg in writes(inst) {
                    clear_bit(&mut live, reg);
                }
                let read = reads(&inst.op);
                take(&live, &read, &mut lasts[at]);
                for reg in read {
                    set_bit(&mut live, reg);
                }
            }
            lasts
        })
        .collect()
}
