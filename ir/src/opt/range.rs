//! Overflow, bounds-check, and null-check proofs: rewrites provably safe arithmetic, indexing, and pointer operations into unchecked forms.

use std::collections::{HashMap, HashSet};

use mote_base::Interner;
use mote_semantics::{BinaryOp, BuiltinTy, IntTy, Program, TyKind, UnaryOp};

use crate::ir::{BlockId, Callee, Const, Function, Inst, Op, Operand, RegId, Terminator};
use crate::uses::writes;

/// The least and the greatest value a register holds.
type Bounds = HashMap<RegId, (i128, i128)>;

#[derive(Clone, Default)]
struct State {
    bounds: Bounds,
    /// `len_reg -> seq_reg` when `len_reg` holds `len(seq_reg)`.
    len_of: HashMap<RegId, RegId>,
    /// `idx_reg -> { seq_reg }` when `idx_reg < len(seq_reg)`.
    less_than_len: HashMap<RegId, HashSet<RegId>>,
    /// `a -> { b }` when `a < b`.
    less_than_reg: HashMap<RegId, HashSet<RegId>>,
    /// `Pointer<T>` registers proven non-null.
    non_null: HashSet<RegId>,
    /// `addr_reg -> ptr_reg` when `addr_reg` holds `ptr_reg.address`.
    ptr_addr_of: HashMap<RegId, RegId>,
}

impl State {
    fn join(&self, other: &Self) -> Self {
        let mut bounds = self.bounds.clone();
        bounds.retain(|reg, range| {
            other.bounds.get(reg).is_some_and(|r| {
                *range = (range.0.min(r.0), range.1.max(r.1));
                true
            })
        });
        let mut len_of = self.len_of.clone();
        len_of.retain(|reg, seq| other.len_of.get(reg) == Some(seq));
        let mut less_than_len = self.less_than_len.clone();
        less_than_len.retain(|reg, seqs| {
            let Some(other_seqs) = other.less_than_len.get(reg) else { return false };
            seqs.retain(|s| other_seqs.contains(s));
            !seqs.is_empty()
        });
        let mut less_than_reg = self.less_than_reg.clone();
        less_than_reg.retain(|reg, bs| {
            let Some(other_bs) = other.less_than_reg.get(reg) else { return false };
            bs.retain(|b| other_bs.contains(b));
            !bs.is_empty()
        });
        let mut non_null = self.non_null.clone();
        non_null.retain(|p| other.non_null.contains(p));
        let mut ptr_addr_of = self.ptr_addr_of.clone();
        ptr_addr_of.retain(|reg, ptr| other.ptr_addr_of.get(reg) == Some(ptr));
        Self { bounds, len_of, less_than_len, less_than_reg, non_null, ptr_addr_of }
    }

    fn kill_reg(&mut self, reg: RegId) {
        self.bounds.remove(&reg);
        self.len_of.remove(&reg);
        self.len_of.retain(|_, seq| *seq != reg);
        self.less_than_len.remove(&reg);
        for seqs in self.less_than_len.values_mut() {
            seqs.remove(&reg);
        }
        self.less_than_len.retain(|_, seqs| !seqs.is_empty());
        self.less_than_reg.remove(&reg);
        for bs in self.less_than_reg.values_mut() {
            bs.remove(&reg);
        }
        self.less_than_reg.retain(|_, bs| !bs.is_empty());
        self.non_null.remove(&reg);
        self.ptr_addr_of.remove(&reg);
        self.ptr_addr_of.retain(|_, ptr| *ptr != reg);
    }

    fn kill_list_lengths(&mut self, function: &Function, program: &Program) {
        let is_list = |seq: RegId| matches!(program.types.kind(function.regs[seq].ty), TyKind::Builtin { kind: BuiltinTy::List, .. });
        self.len_of.retain(|_, seq| !is_list(*seq));
        for seqs in self.less_than_len.values_mut() {
            seqs.retain(|seq| !is_list(*seq));
        }
        self.less_than_len.retain(|_, seqs| !seqs.is_empty());
    }
}

/// The integer type of a register that is not a cell.
fn int_of(function: &Function, program: &Program, reg: RegId) -> Option<IntTy> {
    match program.types.kind(function.regs[reg].ty) {
        TyKind::Int(int) if !function.regs[reg].cell => Some(*int),
        _ => None,
    }
}

fn is_pointer(function: &Function, program: &Program, reg: RegId) -> bool {
    !function.regs[reg].cell && matches!(program.types.kind(function.regs[reg].ty), TyKind::Builtin { kind: BuiltinTy::Pointer, .. })
}

fn is_list(function: &Function, program: &Program, reg: RegId) -> bool {
    matches!(program.types.kind(function.regs[reg].ty), TyKind::Builtin { kind: BuiltinTy::List, .. })
}

fn range_of(function: &Function, program: &Program, bounds: &Bounds, operand: &Operand) -> Option<(i128, i128)> {
    match operand {
        Operand::Const(Const::Int(value)) => Some((*value, *value)),
        Operand::Reg(reg) => {
            let int = int_of(function, program, *reg)?;
            Some(bounds.get(reg).copied().unwrap_or((int.min(), int.max())))
        }
        Operand::Const(_) => None,
    }
}

/// The bounds of `left op right` when it does not fault.
fn combine(op: BinaryOp, (a_low, a_high): (i128, i128), (b_low, b_high): (i128, i128)) -> Option<(i128, i128)> {
    match op {
        BinaryOp::Add => Some((a_low.checked_add(b_low)?, a_high.checked_add(b_high)?)),
        BinaryOp::Sub => Some((a_low.checked_sub(b_high)?, a_high.checked_sub(b_low)?)),
        BinaryOp::Mul => {
            let products = [
                a_low.checked_mul(b_low)?,
                a_low.checked_mul(b_high)?,
                a_high.checked_mul(b_low)?,
                a_high.checked_mul(b_high)?,
            ];
            Some((*products.iter().min()?, *products.iter().max()?))
        }
        _ => None,
    }
}

/// The intrinsic that does the operation without a check.
fn wrapping(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::Add => Some("num_wrapping_add"),
        BinaryOp::Sub => Some("num_wrapping_sub"),
        BinaryOp::Mul => Some("num_wrapping_mul"),
        _ => None,
    }
}

fn may_mutate_list_length(inst: &Inst, interner: &Interner) -> bool {
    match &inst.op {
        Op::SetSlice { .. } => true,
        Op::Call { callee: Callee::Function(_) | Callee::Value(_) | Callee::Native(_) | Callee::TraitObjMethod { .. }, .. } => true,
        Op::Call { callee: Callee::Intrinsic(name), .. } => matches!(interner.resolve(*name), "list_push" | "list_pop" | "list_clear" | "list_set_slice"),
        _ => false,
    }
}

/// What the instruction leaves in the state.
fn transfer(function: &Function, program: &Program, interner: &Interner, inst: &Inst, state: &mut State) {
    let found_bounds = inst.dest.and_then(|dest| {
        let int = int_of(function, program, dest)?;
        let (low, high) = match &inst.op {
            Op::Copy(source) => range_of(function, program, &state.bounds, source)?,
            Op::Binary { op, left, right } => combine(*op, range_of(function, program, &state.bounds, left)?, range_of(function, program, &state.bounds, right)?)?,
            Op::Len(_) => (0, i64::MAX as i128),
            Op::Call { callee: Callee::Intrinsic(name), .. } if matches!(interner.resolve(*name), "array_len" | "list_len") => (0, i64::MAX as i128),
            Op::Call { callee: Callee::Intrinsic(name), args, .. } if interner.resolve(*name) == "num_wrapping_add" => {
                let [left, right] = args.as_slice() else { return None };
                combine(BinaryOp::Add, range_of(function, program, &state.bounds, left)?, range_of(function, program, &state.bounds, right)?)?
            }
            Op::Call { callee: Callee::Intrinsic(name), args, .. } if interner.resolve(*name) == "num_wrapping_sub" => {
                let [left, right] = args.as_slice() else { return None };
                combine(BinaryOp::Sub, range_of(function, program, &state.bounds, left)?, range_of(function, program, &state.bounds, right)?)?
            }
            _ => return None,
        };
        let (low, high) = (low.max(int.min()), high.min(int.max()));
        (low <= high).then_some((dest, (low, high)))
    });

    let copy_src = match &inst.op {
        Op::Copy(Operand::Reg(src)) => Some(*src),
        _ => None,
    };
    let copied_len = copy_src.and_then(|s| state.len_of.get(&s).copied());
    let copied_lt_len = copy_src.and_then(|s| state.less_than_len.get(&s).cloned());
    let copied_lt_reg = copy_src.and_then(|s| state.less_than_reg.get(&s).cloned());
    let copied_non_null = copy_src.is_some_and(|s| state.non_null.contains(&s));
    let copied_ptr_addr = copy_src.and_then(|s| state.ptr_addr_of.get(&s).copied());

    let new_len_of = match &inst.op {
        Op::Len(Operand::Reg(seq)) => Some(*seq),
        Op::Call { callee: Callee::Intrinsic(name), args, .. } if matches!(interner.resolve(*name), "array_len" | "list_len") => {
            args.first().and_then(|arg| if let Operand::Reg(seq) = arg { Some(*seq) } else { None })
        }
        _ => None,
    };

    let new_ptr_addr = match &inst.op {
        Op::Field { object: Operand::Reg(ptr), index: 0 } if is_pointer(function, program, *ptr) => Some(*ptr),
        _ => None,
    };

    let alloc_non_null = match &inst.op {
        Op::Call { callee: Callee::Intrinsic(name), args, .. } if interner.resolve(*name) == "ptr_alloc" => {
            args.first().and_then(|count| range_of(function, program, &state.bounds, count)).is_some_and(|(low, _)| low >= 1)
        }
        _ => false,
    };

    let deref_non_null = match &inst.op {
        Op::Call { callee: Callee::Intrinsic(name), args, .. } if matches!(interner.resolve(*name), "ptr_load" | "ptr_store" | "ptr_offset" | "simd_load_ptr" | "simd_store_ptr") => {
            args.first().and_then(|arg| if let Operand::Reg(ptr) = arg { Some(*ptr) } else { None })
        }
        _ => None,
    };

    let offset_non_null = matches!(&inst.op, Op::Call { callee: Callee::Intrinsic(name), .. } if matches!(interner.resolve(*name), "ptr_offset" | "ptr_offset_nonnull"));

    for reg in writes(inst) {
        state.kill_reg(reg);
    }
    if may_mutate_list_length(inst, interner) {
        state.kill_list_lengths(function, program);
    }

    if let Some((dest, range)) = found_bounds {
        state.bounds.insert(dest, range);
    }
    if let Some(dest) = inst.dest {
        if let Some(seq) = copied_len {
            state.len_of.insert(dest, seq);
        }
        if let Some(seqs) = copied_lt_len {
            state.less_than_len.insert(dest, seqs);
        }
        if let Some(bs) = copied_lt_reg {
            state.less_than_reg.insert(dest, bs);
        }
        if copied_non_null {
            state.non_null.insert(dest);
        }
        if let Some(ptr) = copied_ptr_addr {
            state.ptr_addr_of.insert(dest, ptr);
        }
        if let Some(seq) = new_len_of {
            state.len_of.insert(dest, seq);
        }
        if let Some(ptr) = new_ptr_addr {
            state.ptr_addr_of.insert(dest, ptr);
        }
        if alloc_non_null && is_pointer(function, program, dest) {
            state.non_null.insert(dest);
        }
        if offset_non_null && is_pointer(function, program, dest) {
            state.non_null.insert(dest);
        }
    }
    if let Some(ptr) = deref_non_null
        && is_pointer(function, program, ptr)
    {
        state.non_null.insert(ptr);
    }
}

/// `a < b` when `strict`, else `a <= b`.
struct Order<'a> {
    a: &'a Operand,
    b: &'a Operand,
    strict: bool,
}

/// Narrows `state` by what the edge of the branch says.
fn refine(function: &Function, program: &Program, block: BlockId, mut taken: bool, state: &mut State) {
    let data = &function.blocks[block];
    let Terminator::Branch { condition: Operand::Reg(condition), .. } = &data.term else { return };
    let mut at = match data.insts.iter().rposition(|inst| writes(inst).any(|reg| reg == *condition)) {
        Some(at) => at,
        None => return,
    };
    while let Op::Unary { op: UnaryOp::Not, operand: Operand::Reg(inner) } = &data.insts[at].op {
        let Some(prev) = data.insts[..at].iter().rposition(|inst| writes(inst).any(|reg| reg == *inner)) else { return };
        taken = !taken;
        at = prev;
    }
    let Op::Binary { op, left, right } = &data.insts[at].op else { return };
    let unchanged = |operand: &Operand| match operand {
        Operand::Reg(reg) => data.insts[at + 1..].iter().all(|inst| writes(inst).all(|written| written != *reg)),
        Operand::Const(_) => true,
    };
    if !unchanged(left) || !unchanged(right) {
        return;
    }

    if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
        let nonzero = (*op == BinaryOp::NotEq && taken) || (*op == BinaryOp::Eq && !taken);
        if nonzero {
            let addr_reg = match (left, right) {
                (Operand::Reg(r), Operand::Const(Const::Int(0))) | (Operand::Const(Const::Int(0)), Operand::Reg(r)) => Some(*r),
                _ => None,
            };
            if let Some(addr) = addr_reg
                && let Some(&ptr) = state.ptr_addr_of.get(&addr)
                && data.insts[at + 1..].iter().all(|inst| writes(inst).all(|written| written != ptr))
            {
                state.non_null.insert(ptr);
            }
        }
        return;
    }

    let order = match (op, taken) {
        (BinaryOp::Lt, true) | (BinaryOp::GtEq, false) => Order { a: left, b: right, strict: true },
        (BinaryOp::LtEq, true) | (BinaryOp::Gt, false) => Order { a: left, b: right, strict: false },
        (BinaryOp::Gt, true) | (BinaryOp::LtEq, false) => Order { a: right, b: left, strict: true },
        (BinaryOp::GtEq, true) | (BinaryOp::Lt, false) => Order { a: right, b: left, strict: false },
        _ => return,
    };

    let (Some((a_low, a_high)), Some((b_low, b_high))) = (range_of(function, program, &state.bounds, order.a), range_of(function, program, &state.bounds, order.b)) else { return };
    let gap = i128::from(order.strict);
    if let Operand::Reg(reg) = order.a {
        let high = a_high.min(b_high - gap);
        if a_low <= high {
            state.bounds.insert(*reg, (a_low, high));
        }
    }
    if let Operand::Reg(reg) = order.b {
        let low = b_low.max(a_low + gap);
        if low <= b_high {
            state.bounds.insert(*reg, (low, b_high));
        }
    }

    if let (Operand::Reg(a), Operand::Reg(b)) = (order.a, order.b) {
        if order.strict {
            state.less_than_reg.entry(*a).or_default().insert(*b);
            if let Some(&seq) = state.len_of.get(b) {
                state.less_than_len.entry(*a).or_default().insert(seq);
            }
        }
        if let Some(seqs) = state.less_than_len.get(b).cloned() {
            state.less_than_len.entry(*a).or_default().extend(seqs);
        }
    }
}

/// The blocks reachable from the entry, each after every block that can come before it without a loop.
fn reverse_postorder(function: &Function) -> Vec<BlockId> {
    let mut seen: HashSet<BlockId> = HashSet::from([function.entry]);
    let mut stack: Vec<(BlockId, Vec<BlockId>)> = vec![(function.entry, function.blocks[function.entry].term.targets())];
    let mut done = Vec::new();
    while let Some((block, pending)) = stack.last_mut() {
        match pending.pop() {
            Some(next) => {
                if seen.insert(next) {
                    stack.push((next, function.blocks[next].term.targets()));
                }
            }
            None => {
                done.push(*block);
                stack.pop();
            }
        }
    }
    done.reverse();
    done
}

/// Blocks in the natural loop headed at `header` formed by `back_edges`.
fn natural_loop_blocks(edges: &HashMap<BlockId, Vec<(BlockId, Option<bool>)>>, header: BlockId, back_edges: &[BlockId]) -> HashSet<BlockId> {
    let mut loop_blocks = HashSet::from([header]);
    let mut work: Vec<BlockId> = back_edges.to_vec();
    while let Some(block) = work.pop() {
        if !loop_blocks.insert(block) {
            continue;
        }
        for &(pred, _) in edges.get(&block).map(Vec::as_slice).unwrap_or_default() {
            if !loop_blocks.contains(&pred) {
                work.push(pred);
            }
        }
    }
    loop_blocks
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepDir {
    Inc,
    Dec,
}

/// Checks if every write to `reg` inside `loop_blocks` is a constant positive-step increment (`Inc`) or decrement (`Dec`).
fn monotonic_step(function: &Function, interner: &Interner, loop_blocks: &HashSet<BlockId>, reg: RegId) -> Option<StepDir> {
    let mut dir: Option<StepDir> = None;
    for &b in loop_blocks {
        let insts = &function.blocks[b].insts;
        for (at, inst) in insts.iter().enumerate() {
            if !writes(inst).any(|w| w == reg) {
                continue;
            }
            let step = match &inst.op {
                Op::Binary { op, left: Operand::Reg(l), right: Operand::Const(Const::Int(c)) } if *l == reg && *c > 0 => match op {
                    BinaryOp::Add => Some(StepDir::Inc),
                    BinaryOp::Sub => Some(StepDir::Dec),
                    _ => None,
                },
                Op::Call { callee: Callee::Intrinsic(name), args, .. } if matches!(args.as_slice(), [Operand::Reg(l), Operand::Const(Const::Int(c))] if *l == reg && *c > 0) => match interner.resolve(*name) {
                    "num_wrapping_add" => Some(StepDir::Inc),
                    "num_wrapping_sub" => Some(StepDir::Dec),
                    _ => None,
                },
                Op::Copy(Operand::Reg(tmp)) if at > 0 => {
                    let prev = &insts[at - 1];
                    if prev.dest == Some(*tmp) {
                        match &prev.op {
                            Op::Binary { op, left: Operand::Reg(l), right: Operand::Const(Const::Int(c)) } if *l == reg && *c > 0 => match op {
                                BinaryOp::Add => Some(StepDir::Inc),
                                BinaryOp::Sub => Some(StepDir::Dec),
                                _ => None,
                            },
                            Op::Call { callee: Callee::Intrinsic(name), args, .. } if matches!(args.as_slice(), [Operand::Reg(l), Operand::Const(Const::Int(c))] if *l == reg && *c > 0) => match interner.resolve(*name) {
                                "num_wrapping_add" => Some(StepDir::Inc),
                                "num_wrapping_sub" => Some(StepDir::Dec),
                                _ => None,
                            },
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            }?;
            match dir {
                None => dir = Some(step),
                Some(prev) if prev != step => return None,
                Some(_) => {}
            }
        }
    }
    dir
}

/// Preserves loop-invariant facts and monotonic induction-variable bounds at a loop header.
fn preserve_loop_header(function: &Function, program: &Program, interner: &Interner, edges: &HashMap<BlockId, Vec<(BlockId, Option<bool>)>>, header: BlockId, entry_state: &State, back_edges: &[BlockId]) -> State {
    let loop_blocks = natural_loop_blocks(edges, header, back_edges);
    let mut loop_writes = HashSet::new();
    let mut mutates_list_len = false;
    for &b in &loop_blocks {
        for inst in &function.blocks[b].insts {
            for w in writes(inst) {
                loop_writes.insert(w);
            }
            if may_mutate_list_length(inst, interner) {
                mutates_list_len = true;
            }
        }
    }
    let seq_len_stable = |seq: RegId| !loop_writes.contains(&seq) && (!is_list(function, program, seq) || !mutates_list_len);

    let mut out = State::default();
    for (&reg, &(low, high)) in &entry_state.bounds {
        if !loop_writes.contains(&reg) {
            out.bounds.insert(reg, (low, high));
        } else if let Some(int) = int_of(function, program, reg)
            && let Some(dir) = monotonic_step(function, interner, &loop_blocks, reg)
        {
            match dir {
                StepDir::Inc if low >= 0 => {
                    out.bounds.insert(reg, (low, int.max()));
                }
                StepDir::Dec => {
                    out.bounds.insert(reg, (int.min(), high));
                    if let Some(seqs) = entry_state.less_than_len.get(&reg) {
                        let kept: HashSet<RegId> = seqs.iter().copied().filter(|&s| seq_len_stable(s)).collect();
                        if !kept.is_empty() {
                            out.less_than_len.insert(reg, kept);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for (&reg, &seq) in &entry_state.len_of {
        if !loop_writes.contains(&reg) && seq_len_stable(seq) {
            out.len_of.insert(reg, seq);
        }
    }
    for (&reg, seqs) in &entry_state.less_than_len {
        if !loop_writes.contains(&reg) {
            let kept: HashSet<RegId> = seqs.iter().copied().filter(|&s| seq_len_stable(s)).collect();
            if !kept.is_empty() {
                out.less_than_len.insert(reg, kept);
            }
        }
    }
    for (&a, bs) in &entry_state.less_than_reg {
        if !loop_writes.contains(&a) {
            let kept: HashSet<RegId> = bs.iter().copied().filter(|b| !loop_writes.contains(b)).collect();
            if !kept.is_empty() {
                out.less_than_reg.insert(a, kept);
            }
        }
    }
    for &p in &entry_state.non_null {
        if !loop_writes.contains(&p) {
            out.non_null.insert(p);
        }
    }
    for (&addr, &ptr) in &entry_state.ptr_addr_of {
        if !loop_writes.contains(&addr) && !loop_writes.contains(&ptr) {
            out.ptr_addr_of.insert(addr, ptr);
        }
    }
    out
}

fn in_bounds(function: &Function, program: &Program, state: &State, object: &Operand, index: &Operand) -> bool {
    let Operand::Reg(seq) = object else { return false };
    let Some((low, high)) = range_of(function, program, &state.bounds, index) else { return false };
    if low < 0 {
        return false;
    }
    if let TyKind::FixedArray(_, count) = program.types.kind(function.regs[*seq].ty)
        && let Some(len) = count.as_u32()
    {
        return high < i128::from(len);
    }
    match index {
        Operand::Reg(idx) => state.less_than_len.get(idx).is_some_and(|seqs| seqs.contains(seq)),
        Operand::Const(_) => false,
    }
}

enum Rewrite {
    Wrapping(BlockId, usize, BinaryOp),
    UncheckedIndex(BlockId, usize),
    Intrinsic(BlockId, usize, &'static str),
}

/// Rewrites each operation that cannot overflow, go out of bounds, or dereference null into its unchecked form; true when something changed.
pub(super) fn prove(function: &mut Function, program: &Program, interner: &mut Interner) -> bool {
    let order = reverse_postorder(function);
    let mut edges: HashMap<BlockId, Vec<(BlockId, Option<bool>)>> = HashMap::new();
    for &id in &order {
        let term = &function.blocks[id].term;
        let targets = term.targets();
        let sides = matches!(term, Terminator::Branch { then, otherwise, .. } if then != otherwise);
        for (position, target) in targets.into_iter().enumerate() {
            edges.entry(target).or_default().push((id, sides.then_some(position == 0)));
        }
    }
    let mut rewrites: Vec<Rewrite> = Vec::new();
    let mut out: HashMap<BlockId, State> = HashMap::new();
    for &id in &order {
        let mut entry_state: Option<State> = None;
        let mut back_edges: Vec<BlockId> = Vec::new();
        if id != function.entry {
            for &(from, side) in edges.get(&id).map(Vec::as_slice).unwrap_or_default() {
                let Some(held) = out.get(&from) else {
                    back_edges.push(from);
                    continue;
                };
                let mut arriving = held.clone();
                if let Some(taken) = side {
                    refine(function, program, from, taken, &mut arriving);
                }
                entry_state = Some(match entry_state {
                    None => arriving,
                    Some(so_far) => so_far.join(&arriving),
                });
            }
        }
        let mut state = match (entry_state, back_edges.is_empty()) {
            (None, _) => State::default(),
            (Some(s), true) => s,
            (Some(s), false) => preserve_loop_header(function, program, interner, &edges, id, &s, &back_edges),
        };
        for (at, inst) in function.blocks[id].insts.iter().enumerate() {
            match &inst.op {
                Op::Binary { op, left, right } => {
                    if let Some(dest) = inst.dest {
                        let both_constant = matches!((left, right), (Operand::Const(_), Operand::Const(_)));
                        if let (false, Some(int), Some(_), Some(left), Some(right)) = (
                            both_constant,
                            int_of(function, program, dest),
                            wrapping(*op),
                            range_of(function, program, &state.bounds, left),
                            range_of(function, program, &state.bounds, right),
                        ) && let Some((low, high)) = combine(*op, left, right)
                            && int.fits(low)
                            && int.fits(high)
                        {
                            rewrites.push(Rewrite::Wrapping(id, at, *op));
                        }
                    }
                }
                Op::Index { object, index, checked: true } | Op::SetIndex { object, index, checked: true, .. } => {
                    if in_bounds(function, program, &state, object, index) {
                        rewrites.push(Rewrite::UncheckedIndex(id, at));
                    }
                }
                Op::Call { callee: Callee::Intrinsic(name), args, .. } => {
                    let resolved = interner.resolve(*name);
                    match resolved {
                        "array_get" | "list_get" | "array_set" | "list_set" => {
                            if let (Some(seq), Some(idx)) = (args.first(), args.get(1))
                                && in_bounds(function, program, &state, seq, idx)
                            {
                                let unchecked = match resolved {
                                    "array_get" => "array_get_unchecked",
                                    "list_get" => "list_get_unchecked",
                                    "array_set" => "array_set_unchecked",
                                    _ => "list_set_unchecked",
                                };
                                rewrites.push(Rewrite::Intrinsic(id, at, unchecked));
                            }
                        }
                        "ptr_load" | "ptr_store" | "ptr_offset" | "simd_load_ptr" | "simd_store_ptr" => {
                            if let Some(Operand::Reg(ptr)) = args.first()
                                && state.non_null.contains(ptr)
                            {
                                let nonnull = match resolved {
                                    "ptr_load" => "ptr_load_nonnull",
                                    "ptr_store" => "ptr_store_nonnull",
                                    "ptr_offset" => "ptr_offset_nonnull",
                                    "simd_load_ptr" => "simd_load_ptr_nonnull",
                                    _ => "simd_store_ptr_nonnull",
                                };
                                rewrites.push(Rewrite::Intrinsic(id, at, nonnull));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            transfer(function, program, interner, inst, &mut state);
        }
        out.insert(id, state);
    }
    let changed = !rewrites.is_empty();
    for rewrite in rewrites {
        match rewrite {
            Rewrite::Wrapping(id, at, op) => {
                let name = wrapping(op).expect("an operation with a wrapping form");
                let symbol = interner.intern(name);
                let inst = &mut function.blocks[id].insts[at];
                if let Op::Binary { left, right, .. } = &inst.op {
                    inst.op = Op::Call { callee: Callee::Intrinsic(symbol), args: vec![*left, *right], outs: Vec::new() };
                }
            }
            Rewrite::UncheckedIndex(id, at) => {
                let inst = &mut function.blocks[id].insts[at];
                match &mut inst.op {
                    Op::Index { checked, .. } | Op::SetIndex { checked, .. } => *checked = false,
                    _ => {}
                }
            }
            Rewrite::Intrinsic(id, at, name) => {
                let symbol = interner.intern(name);
                let inst = &mut function.blocks[id].insts[at];
                if let Op::Call { callee, .. } = &mut inst.op {
                    *callee = Callee::Intrinsic(symbol);
                }
            }
        }
    }
    changed
}
