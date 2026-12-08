//! Lowers 128-bit portable SIMD intrinsics (`v128`) to Cranelift vector instructions.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{types, Endianness, InstBuilder, MemFlags, Type, Value};
use mote_abi::{FaultKind, ELEMENTS_OFFSET, LENGTH_OFFSET};
use mote_ir::{Const, Inst, Operand, RegId};
use mote_semantics::{BuiltinTy, TyId, TyKind};

use crate::function::Lowering;
use crate::scalar::Num;
use crate::values::{internal, Addr};
use crate::CompileError;

#[derive(Clone, Copy, PartialEq, Eq)]
struct VecSpec {
    clif: Type,
    elem_clif: Type,
    elem_ty: TyId,
    lanes: u32,
    elem_bytes: u32,
    is_float: bool,
}

impl VecSpec {
    fn from_ty(program: &mote_semantics::Program, ty: TyId) -> Result<Self, CompileError> {
        let TyKind::Builtin { kind, .. } = program.types.kind(ty) else {
            return Err(internal("expected SIMD vector type"));
        };
        Ok(match kind {
            BuiltinTy::F32x4 => Self { clif: types::F32X4, elem_clif: types::F32, elem_ty: TyId::FLOAT32, lanes: 4, elem_bytes: 4, is_float: true },
            BuiltinTy::F64x2 => Self { clif: types::F64X2, elem_clif: types::F64, elem_ty: TyId::FLOAT64, lanes: 2, elem_bytes: 8, is_float: true },
            BuiltinTy::I32x4 => Self { clif: types::I32X4, elem_clif: types::I32, elem_ty: TyId::INT32, lanes: 4, elem_bytes: 4, is_float: false },
            BuiltinTy::I64x2 => Self { clif: types::I64X2, elem_clif: types::I64, elem_ty: TyId::INT64, lanes: 2, elem_bytes: 8, is_float: false },
            BuiltinTy::I16x8 => Self { clif: types::I16X8, elem_clif: types::I16, elem_ty: TyId::INT16, lanes: 8, elem_bytes: 2, is_float: false },
            BuiltinTy::I8x16 => Self { clif: types::I8X16, elem_clif: types::I8, elem_ty: TyId::INT8, lanes: 16, elem_bytes: 1, is_float: false },
            _ => return Err(internal("expected SIMD vector type")),
        })
    }
}

impl Lowering<'_, '_, '_> {
    fn as_vec(&mut self, op: &Operand, spec: VecSpec) -> Result<Value, CompileError> {
        let raw = self.num_operand(op, Num::V128)?;
        if spec.clif == types::I8X16 {
            Ok(raw)
        } else {
            Ok(self.b.ins().bitcast(spec.clif, MemFlags::new().with_endianness(Endianness::Little), raw))
        }
    }

    fn set_vec(&mut self, dest: Option<RegId>, spec: VecSpec, val: Value) {
        let raw = if spec.clif == types::I8X16 {
            val
        } else {
            self.b.ins().bitcast(types::I8X16, MemFlags::new().with_endianness(Endianness::Little), val)
        };
        self.set(dest, Some(raw));
    }

    fn ptr_val(&mut self, op: &Operand) -> Result<Value, CompileError> {
        self.num_operand(op, Num::Int { bits: 64, signed: false })
    }

    fn simd_elem_val(&mut self, op: &Operand, spec: VecSpec) -> Result<Value, CompileError> {
        self.operand(op, spec.elem_ty)?.ok_or_else(|| internal("missing SIMD element operand"))
    }

    fn check_array_vec_bounds(&mut self, arr: Value, index: Value, lanes: u32, span: mote_base::Span) -> Value {
        let len = self.load(types::I64, Addr { base: arr, offset: LENGTH_OFFSET as i32 });
        let neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, index, 0);
        let rem = self.b.ins().isub(len, index);
        let short = self.b.ins().icmp_imm(IntCC::SignedLessThan, rem, i64::from(lanes));
        let bad = self.b.ins().bor(neg, short);
        self.fault_if(bad, FaultKind::IndexOutOfRange, span);
        self.b.ins().iadd_imm(arr, i64::from(ELEMENTS_OFFSET))
    }

    fn i64x2_map2(&mut self, a: Value, b: Value, f: impl Fn(&mut Self, Value, Value) -> Value) -> Value {
        let a0 = self.b.ins().extractlane(a, 0);
        let a1 = self.b.ins().extractlane(a, 1);
        let b0 = self.b.ins().extractlane(b, 0);
        let b1 = self.b.ins().extractlane(b, 1);
        let r0 = f(self, a0, b0);
        let r1 = f(self, a1, b1);
        let out = self.b.ins().insertlane(a, r0, 0);
        self.b.ins().insertlane(out, r1, 1)
    }

    pub(crate) fn simd_intrinsic(&mut self, name: &str, inst: &Inst, args: &[Operand], outs: &[RegId]) -> Result<(), CompileError> {
        match (name, args) {
            ("simd_splat", [val]) => {
                let dest = Self::dest_reg(inst)?;
                let spec = VecSpec::from_ty(self.env.program, self.function.regs[dest].ty)?;
                let elem = self.simd_elem_val(val, spec)?;
                let vec = self.b.ins().splat(spec.clif, elem);
                self.set_vec(inst.dest, spec, vec);
            }
            ("simd_load_ptr" | "simd_load_ptr_nonnull", [ptr_op, idx_op]) => {
                let dest = Self::dest_reg(inst)?;
                let spec = VecSpec::from_ty(self.env.program, self.function.regs[dest].ty)?;
                let addr = self.ptr_val(ptr_op)?;
                if name == "simd_load_ptr" {
                    let is_null = self.b.ins().icmp_imm(IntCC::Equal, addr, 0);
                    self.fault_if(is_null, FaultKind::NullPointer, inst.span);
                }
                let index = self.operand(idx_op, TyId::INT)?.ok_or_else(|| internal("missing SIMD index"))?;
                let byte_off = self.b.ins().imul_imm(index, i64::from(spec.elem_bytes));
                let elem_addr = self.b.ins().iadd(addr, byte_off);
                let vec = self.b.ins().load(spec.clif, MemFlags::new().with_notrap(), elem_addr, 0);
                self.set_vec(inst.dest, spec, vec);
            }
            ("simd_store_ptr" | "simd_store_ptr_nonnull", [ptr_op, idx_op, val_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(val_op))?;
                let addr = self.ptr_val(ptr_op)?;
                if name == "simd_store_ptr" {
                    let is_null = self.b.ins().icmp_imm(IntCC::Equal, addr, 0);
                    self.fault_if(is_null, FaultKind::NullPointer, inst.span);
                }
                let index = self.operand(idx_op, TyId::INT)?.ok_or_else(|| internal("missing SIMD index"))?;
                let byte_off = self.b.ins().imul_imm(index, i64::from(spec.elem_bytes));
                let elem_addr = self.b.ins().iadd(addr, byte_off);
                let vec = self.as_vec(val_op, spec)?;
                self.store(vec, Addr { base: elem_addr, offset: 0 });
            }
            ("simd_load_array", [arr_op, idx_op]) => {
                let dest = Self::dest_reg(inst)?;
                let spec = VecSpec::from_ty(self.env.program, self.function.regs[dest].ty)?;
                let arr = self.num_operand(arr_op, Num::Ref)?;
                let index = self.operand(idx_op, TyId::INT)?.ok_or_else(|| internal("missing SIMD index"))?;
                let first = self.check_array_vec_bounds(arr, index, spec.lanes, inst.span);
                let byte_off = self.b.ins().imul_imm(index, i64::from(spec.elem_bytes));
                let elem_addr = self.b.ins().iadd(first, byte_off);
                let vec = self.b.ins().load(spec.clif, MemFlags::new().with_notrap(), elem_addr, 0);
                self.set_vec(inst.dest, spec, vec);
            }
            ("simd_store_array", [arr_op, idx_op, val_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(val_op))?;
                let arr = self.num_operand(arr_op, Num::Ref)?;
                let index = self.operand(idx_op, TyId::INT)?.ok_or_else(|| internal("missing SIMD index"))?;
                let first = self.check_array_vec_bounds(arr, index, spec.lanes, inst.span);
                let byte_off = self.b.ins().imul_imm(index, i64::from(spec.elem_bytes));
                let elem_addr = self.b.ins().iadd(first, byte_off);
                let vec = self.as_vec(val_op, spec)?;
                self.store(vec, Addr { base: elem_addr, offset: 0 });
                for &out in outs {
                    self.copy_into(out, arr_op)?;
                }
            }
            ("simd_extract", [vec_op, lane_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(vec_op))?;
                let vec = self.as_vec(vec_op, spec)?;
                let val = if let Operand::Const(Const::Int(k)) = lane_op
                    && *k >= 0
                    && *k < i128::from(spec.lanes)
                {
                    self.b.ins().extractlane(vec, *k as u8)
                } else {
                    let lane = self.operand(lane_op, TyId::INT)?.ok_or_else(|| internal("missing lane"))?;
                    let outside = self.b.ins().icmp_imm(IntCC::UnsignedGreaterThanOrEqual, lane, i64::from(spec.lanes));
                    self.fault_if(outside, FaultKind::IndexOutOfRange, inst.span);
                    let slot = self.temp(16);
                    self.store(vec, slot);
                    let byte_off = self.b.ins().imul_imm(lane, i64::from(spec.elem_bytes));
                    let base = self.address(slot);
                    let addr = self.b.ins().iadd(base, byte_off);
                    self.b.ins().load(spec.elem_clif, MemFlags::new().with_notrap(), addr, 0)
                };
                self.set(inst.dest, Some(val));
            }
            ("simd_replace", [vec_op, lane_op, val_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(vec_op))?;
                let vec = self.as_vec(vec_op, spec)?;
                let elem = self.simd_elem_val(val_op, spec)?;
                let out = if let Operand::Const(Const::Int(k)) = lane_op
                    && *k >= 0
                    && *k < i128::from(spec.lanes)
                {
                    self.b.ins().insertlane(vec, elem, *k as u8)
                } else {
                    let lane = self.operand(lane_op, TyId::INT)?.ok_or_else(|| internal("missing lane"))?;
                    let outside = self.b.ins().icmp_imm(IntCC::UnsignedGreaterThanOrEqual, lane, i64::from(spec.lanes));
                    self.fault_if(outside, FaultKind::IndexOutOfRange, inst.span);
                    let slot = self.temp(16);
                    self.store(vec, slot);
                    let byte_off = self.b.ins().imul_imm(lane, i64::from(spec.elem_bytes));
                    let base = self.address(slot);
                    let addr = self.b.ins().iadd(base, byte_off);
                    self.store(elem, Addr { base: addr, offset: 0 });
                    self.b.ins().load(spec.clif, MemFlags::new().with_notrap(), slot.base, slot.offset)
                };
                self.set_vec(inst.dest, spec, out);
            }
            ("simd_add" | "simd_sub" | "simd_mul" | "simd_div" | "simd_min" | "simd_max" | "simd_bitand" | "simd_bitor" | "simd_bitxor" | "simd_eq" | "simd_lt" | "simd_le" | "simd_gt" | "simd_ge", [a_op, b_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(a_op))?;
                let a = self.as_vec(a_op, spec)?;
                let b = self.as_vec(b_op, spec)?;
                let out = match name {
                    "simd_add" => if spec.is_float { self.b.ins().fadd(a, b) } else { self.b.ins().iadd(a, b) },
                    "simd_sub" => if spec.is_float { self.b.ins().fsub(a, b) } else { self.b.ins().isub(a, b) },
                    "simd_mul" => {
                        if spec.is_float {
                            self.b.ins().fmul(a, b)
                        } else if spec.clif == types::I64X2 {
                            self.i64x2_map2(a, b, |this, x, y| this.b.ins().imul(x, y))
                        } else {
                            self.b.ins().imul(a, b)
                        }
                    }
                    "simd_div" => {
                        if !spec.is_float {
                            return Err(internal("simd_div requires float vector"));
                        }
                        self.b.ins().fdiv(a, b)
                    }
                    "simd_min" => {
                        if spec.is_float {
                            self.b.ins().fmin(a, b)
                        } else if spec.clif == types::I64X2 {
                            self.i64x2_map2(a, b, |this, x, y| {
                                let lt = this.b.ins().icmp(IntCC::SignedLessThan, x, y);
                                this.b.ins().select(lt, x, y)
                            })
                        } else {
                            self.b.ins().smin(a, b)
                        }
                    }
                    "simd_max" => {
                        if spec.is_float {
                            self.b.ins().fmax(a, b)
                        } else if spec.clif == types::I64X2 {
                            self.i64x2_map2(a, b, |this, x, y| {
                                let gt = this.b.ins().icmp(IntCC::SignedGreaterThan, x, y);
                                this.b.ins().select(gt, x, y)
                            })
                        } else {
                            self.b.ins().smax(a, b)
                        }
                    }
                    "simd_bitand" => self.b.ins().band(a, b),
                    "simd_bitor" => self.b.ins().bor(a, b),
                    "simd_bitxor" => self.b.ins().bxor(a, b),
                    "simd_eq" => if spec.is_float { self.b.ins().fcmp(FloatCC::Equal, a, b) } else { self.b.ins().icmp(IntCC::Equal, a, b) },
                    "simd_lt" => if spec.is_float { self.b.ins().fcmp(FloatCC::LessThan, a, b) } else { self.b.ins().icmp(IntCC::SignedLessThan, a, b) },
                    "simd_le" => if spec.is_float { self.b.ins().fcmp(FloatCC::LessThanOrEqual, a, b) } else { self.b.ins().icmp(IntCC::SignedLessThanOrEqual, a, b) },
                    "simd_gt" => if spec.is_float { self.b.ins().fcmp(FloatCC::GreaterThan, a, b) } else { self.b.ins().icmp(IntCC::SignedGreaterThan, a, b) },
                    "simd_ge" => if spec.is_float { self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, a, b) } else { self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, a, b) },
                    _ => unreachable!(),
                };
                self.set_vec(inst.dest, spec, out);
            }
            ("simd_fma", [a_op, b_op, c_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(a_op))?;
                if !spec.is_float {
                    return Err(internal("simd_fma requires float vector"));
                }
                let a = self.as_vec(a_op, spec)?;
                let b = self.as_vec(b_op, spec)?;
                let c = self.as_vec(c_op, spec)?;
                let has_fma = self.env.clif.isa().isa_flags().iter().any(|v| v.name == "has_fma" && v.as_bool() == Some(true));
                let out = if has_fma {
                    self.b.ins().fma(a, b, c)
                } else {
                    let prod = self.b.ins().fmul(a, b);
                    self.b.ins().fadd(prod, c)
                };
                self.set_vec(inst.dest, spec, out);
            }
            ("simd_select", [mask_op, a_op, b_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(a_op))?;
                let mask = self.as_vec(mask_op, spec)?;
                let a = self.as_vec(a_op, spec)?;
                let b = self.as_vec(b_op, spec)?;
                let out = self.b.ins().bitselect(mask, a, b);
                self.set_vec(inst.dest, spec, out);
            }
            ("simd_neg" | "simd_abs" | "simd_sqrt" | "simd_bitnot", [a_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(a_op))?;
                let a = self.as_vec(a_op, spec)?;
                let out = match name {
                    "simd_neg" => if spec.is_float { self.b.ins().fneg(a) } else { self.b.ins().ineg(a) },
                    "simd_abs" => {
                        if spec.is_float {
                            self.b.ins().fabs(a)
                        } else if spec.clif == types::I64X2 {
                            let zero = self.b.ins().iconst(types::I64, 0);
                            let a0 = self.b.ins().extractlane(a, 0);
                            let a1 = self.b.ins().extractlane(a, 1);
                            let n0 = self.b.ins().isub(zero, a0);
                            let n1 = self.b.ins().isub(zero, a1);
                            let lt0 = self.b.ins().icmp_imm(IntCC::SignedLessThan, a0, 0);
                            let lt1 = self.b.ins().icmp_imm(IntCC::SignedLessThan, a1, 0);
                            let r0 = self.b.ins().select(lt0, n0, a0);
                            let r1 = self.b.ins().select(lt1, n1, a1);
                            let out = self.b.ins().insertlane(a, r0, 0);
                            self.b.ins().insertlane(out, r1, 1)
                        } else {
                            self.b.ins().iabs(a)
                        }
                    }
                    "simd_sqrt" => {
                        if !spec.is_float {
                            return Err(internal("simd_sqrt requires float vector"));
                        }
                        self.b.ins().sqrt(a)
                    }
                    "simd_bitnot" => self.b.ins().bnot(a),
                    _ => unreachable!(),
                };
                self.set_vec(inst.dest, spec, out);
            }
            ("simd_sum" | "simd_min_lane" | "simd_max_lane", [a_op]) => {
                let spec = VecSpec::from_ty(self.env.program, self.ty_of(a_op))?;
                let a = self.as_vec(a_op, spec)?;
                let mut acc = self.b.ins().extractlane(a, 0);
                for lane in 1..spec.lanes {
                    let v = self.b.ins().extractlane(a, lane as u8);
                    acc = match (name, spec.is_float) {
                        ("simd_sum", true) => self.b.ins().fadd(acc, v),
                        ("simd_sum", false) => self.b.ins().iadd(acc, v),
                        ("simd_min_lane", true) => self.b.ins().fmin(acc, v),
                        ("simd_min_lane", false) => {
                            let lt = self.b.ins().icmp(IntCC::SignedLessThan, acc, v);
                            self.b.ins().select(lt, acc, v)
                        }
                        ("simd_max_lane", true) => self.b.ins().fmax(acc, v),
                        ("simd_max_lane", false) => {
                            let gt = self.b.ins().icmp(IntCC::SignedGreaterThan, acc, v);
                            self.b.ins().select(gt, acc, v)
                        }
                        _ => unreachable!(),
                    };
                }
                self.set(inst.dest, Some(acc));
            }
            _ => return Err(internal(&format!("unknown SIMD intrinsic `{name}`"))),
        }
        Ok(())
    }
}
