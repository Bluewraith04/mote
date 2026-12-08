//! Dead code: an instruction whose results are never read and that cannot fault or change anything.

use mote_base::Interner;
use mote_semantics::{BinaryOp, Program, TyKind, UnaryOp};

use crate::facts::live::{clear_bit, ends_with, get_bit, live_in_bits, live_out_bits, set_bit};
use crate::intrinsics;
use crate::ir::{Callee, Function, Inst, Op};
use crate::uses::{reads, writes};

/// Whether dropping the instruction, when nothing reads its results, changes no behavior.
fn removable(function: &Function, program: &Program, interner: &Interner, inst: &Inst) -> bool {
    let result = inst.dest.map(|dest| program.types.kind(function.regs[dest].ty));
    match &inst.op {
        Op::Copy(_)
        | Op::Show(_)
        | Op::Concat(_)
        | Op::Convert { .. }
        | Op::Cast(_)
        | Op::Tuple(_)
        | Op::List(_)
        | Op::Array(_)
        | Op::Record(_)
        | Op::Variant { .. }
        | Op::Range { .. }
        | Op::Field { .. }
        | Op::TupleField { .. }
        | Op::Len(_)
        | Op::NewCell(_)
        | Op::LoadCell(_)
        | Op::LoadGlobal(_)
        | Op::IsSome(_)
        | Op::SomePayload(_)
        | Op::VariantTag(_)
        | Op::IsVariant { .. }
        | Op::VariantField { .. }
        | Op::IsType { .. }
        | Op::UnionPayload { .. }
        | Op::Closure { .. }
        | Op::Stream { .. }
        | Op::FrameLoad(_)
        | Op::Detach(_) => true,
        Op::Index { checked: false, .. } => true,
        Op::Unary { op, .. } => match op {
            UnaryOp::Neg => matches!(result, Some(TyKind::Float(_))),
            UnaryOp::Not | UnaryOp::BitNot => true,
        },
        Op::Binary { op, .. } => match op {
            BinaryOp::Eq | BinaryOp::NotEq | BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq | BinaryOp::And | BinaryOp::Or | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => true,
            _ => matches!(result, Some(TyKind::Float(_) | TyKind::String)),
        },
        Op::Call { callee: Callee::Intrinsic(name), .. } => intrinsics::lookup(interner.resolve(*name)).is_some_and(|row| row.removable()),
        _ => false,
    }
}

/// Removes the instructions that are removable and whose results are dead; true when something went.
pub(super) fn remove(function: &mut Function, program: &Program, interner: &Interner) -> bool {
    let (live_in, words) = live_in_bits(function);
    let mut live = vec![0u64; words];
    let ids: Vec<_> = function.blocks.iter().map(|(id, _)| id).collect();
    let mut changed = false;
    for id in ids {
        let block = &function.blocks[id];
        live_out_bits(block, &live_in, words, &mut live);
        for reg in ends_with(function, &block.term) {
            set_bit(&mut live, reg);
        }
        let mut keep = vec![true; block.insts.len()];
        for (at, inst) in block.insts.iter().enumerate().rev() {
            if removable(function, program, interner, inst) && writes(inst).all(|reg| !get_bit(&live, reg)) {
                keep[at] = false;
                continue;
            }
            for reg in writes(inst) {
                clear_bit(&mut live, reg);
            }
            for reg in reads(&inst.op) {
                set_bit(&mut live, reg);
            }
        }
        if keep.iter().all(|&kept| kept) {
            continue;
        }
        changed = true;
        let mut at = 0;
        function.blocks[id].insts.retain(|_| {
            at += 1;
            keep[at - 1]
        });
    }
    changed
}
