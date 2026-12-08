//! Lowers calls to external library functions: the C signature, the conversion of each argument and result, and `var` parameters.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, AbiParam, FuncRef, InstBuilder, MemFlags, Signature, StackSlotData, StackSlotKind, Value};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataId, Module as ClifModule};
use mote_abi::{align_up, closure_signature, passing, struct_pass, CType, FaultKind, NativeSig, Passing, RegClass, Scalar, StructPass, TypeId, ELEMENTS_OFFSET, LENGTH_OFFSET};
use mote_base::Span;
use mote_ir::{Function as IrFunction, Inst, Operand, RegId};
use mote_semantics::{DefId, FnTy, TyId, TyKind};

use crate::function::{clif_type, Lowering};
use crate::jit::load_leaves_at;
use mote_runtime::loader::native;
use crate::scalar::Num;
use crate::typetable::TypeMap;
use crate::values::{emit_store, internal, Addr};
use crate::CompileError;

/// A by-value struct of a call: its type, its size, and how the platform passes it.
#[derive(Clone)]
pub(crate) struct StructShape {
    id: TypeId,
    size: u32,
    pass: StructPass,
}

fn is_win64(call_conv: CallConv) -> bool {
    call_conv == CallConv::WindowsFastcall
}

const SYSV_INT_REGS: usize = 6;
const SYSV_SSE_REGS: usize = 8;

/// The integer and floating-point registers the parameters of these types take.
fn register_use(parameters: impl Iterator<Item = types::Type>) -> (usize, usize) {
    parameters.fold((0, 0), |(ints, sses), ty| if ty.is_float() { (ints, sses + 1) } else { (ints + 1, sses) })
}

/// The machine values of one by-value struct argument or result, one per register.
fn register_types(pass: &StructPass) -> Vec<types::Type> {
    match pass {
        StructPass::Registers(classes) => classes.iter().map(|class| if *class == RegClass::Sse { types::F64 } else { types::I64 }).collect(),
        StructPass::Integer => vec![types::I64],
        StructPass::Memory => Vec::new(),
    }
}

/// The C signature of an extern function; a narrow integer is widened by sign or by zero as the type says.
pub(crate) fn c_signature(sig: &NativeSig, call_conv: CallConv) -> Signature {
    call_signature(sig, call_conv, &[], None)
}

/// `c_signature` with the by-value struct of each parameter (by position) and of the result.
pub(crate) fn call_signature(sig: &NativeSig, call_conv: CallConv, structs: &[Option<StructShape>], ret: Option<&StructShape>) -> Signature {
    let mut params = Vec::new();
    let mut stack_words = 0;
    if let Some(shape) = ret
        && shape.pass == StructPass::Memory
    {
        params.push(AbiParam::new(types::I64));
    }
    for (index, param) in sig.params.iter().enumerate() {
        if param.by_ref && param.ty != CType::FixedArray {
            params.push(AbiParam::new(types::I64));
            continue;
        }
        if let Some(Some(shape)) = structs.get(index) {
            match &shape.pass {
                StructPass::Memory if !is_win64(call_conv) => stack_words += shape.size.div_ceil(8),
                StructPass::Memory => params.push(AbiParam::new(types::I64)),
                pass => params.extend(register_types(pass).into_iter().map(AbiParam::new)),
            }
            continue;
        }
        for &scalar in param.ty.scalars() {
            let abi = AbiParam::new(clif_type(scalar));
            params.push(match scalar {
                Scalar::I8 | Scalar::I16 | Scalar::I32 if param.ty.signed() => abi.sext(),
                Scalar::I8 | Scalar::I16 | Scalar::I32 => abi.uext(),
                _ => abi,
            });
        }
    }
    if stack_words > 0 {
        let (ints, sses) = register_use(params.iter().map(|param| param.value_type));
        params.extend((ints..SYSV_INT_REGS).map(|_| AbiParam::new(types::I64)));
        params.extend((sses..SYSV_SSE_REGS).map(|_| AbiParam::new(types::F64)));
        params.extend((0..stack_words).map(|_| AbiParam::new(types::I64)));
    }
    let returns = match ret {
        Some(shape) => register_types(&shape.pass).into_iter().map(AbiParam::new).collect(),
        None => sig.result_scalars().iter().map(|&scalar| AbiParam::new(clif_type(scalar))).collect(),
    };
    Signature { params, returns, call_conv }
}

/// A value of a machine type as 64 bits.
fn to_bits(b: &mut FunctionBuilder, value: Value) -> Value {
    match b.func.dfg.value_type(value) {
        types::I64 => value,
        types::F64 => b.ins().bitcast(types::I64, MemFlags::new(), value),
        types::F32 => {
            let bits = b.ins().bitcast(types::I32, MemFlags::new(), value);
            b.ins().uextend(types::I64, bits)
        }
        _ => b.ins().uextend(types::I64, value),
    }
}

/// The 64 bits made by `to_bits` as a value of the scalar.
fn from_bits(b: &mut FunctionBuilder, bits: Value, scalar: Scalar) -> Value {
    match scalar {
        Scalar::I64 | Scalar::Ref => bits,
        Scalar::F64 => b.ins().bitcast(types::F64, MemFlags::new(), bits),
        Scalar::F32 => {
            let narrow = b.ins().ireduce(types::I32, bits);
            b.ins().bitcast(types::F32, MemFlags::new(), narrow)
        }
        Scalar::V128 => unreachable!("v128 does not cross C-ABI word buffer"),
        other => b.ins().ireduce(clif_type(other), bits),
    }
}

/// The function that calls the external function at `index` of the table with its arguments and result in a block of 64-bit words, for a call that runs on a helper thread.
pub(crate) fn thunk(b: &mut FunctionBuilder, jit: &dyn ClifModule, sig: &NativeSig, slots: DataId, index: usize, call_conv: CallConv) {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let buffer = b.block_params(entry)[0];
    let table = jit.declare_data_in_func(slots, b.func);
    let base = b.ins().symbol_value(types::I64, table);
    let target = b.ins().load(types::I64, MemFlags::trusted(), base, (index * 8) as i32);
    let mut arguments = Vec::new();
    let mut word = 0;
    for param in &sig.params {
        for &scalar in param.scalars() {
            let bits = b.ins().load(types::I64, MemFlags::trusted(), buffer, word * 8);
            arguments.push(from_bits(b, bits, scalar));
            word += 1;
        }
    }
    let reference = b.import_signature(c_signature(sig, call_conv));
    let call = b.ins().call_indirect(reference, target, &arguments);
    if let Some(&result) = b.inst_results(call).first() {
        let bits = to_bits(b, result);
        emit_store(b, bits, Addr { base: buffer, offset: 0 });
    }
    b.ins().return_(&[]);
    b.seal_all_blocks();
}

/// A `var` argument passed by pointer: where the callee left the value, and what it goes back to.
struct ByRef {
    out: RegId,
    ctype: CType,
    ty: TyId,
    at: Addr,
}

/// The marshalled C arguments, the values kept alive across the call, and the `var` arguments to copy back.
type CArgs = (Vec<Value>, Vec<Value>, Vec<ByRef>);

impl Lowering<'_, '_, '_> {
    pub(crate) fn native_call(&mut self, inst: &Inst, def: DefId, args: &[Operand], outs: &[RegId]) -> Result<(), CompileError> {
        let index = *self.env.natives.get(&def).ok_or_else(|| CompileError::internal("an extern fn with no C signature"))?;
        let sig = self.env.link.functions[index].sig.clone();
        let function = self.env.program.defs[def].function().ok_or_else(|| internal("an extern entry that is not a function"))?;
        let (declared, ret): (Vec<TyId>, TyId) = (function.params.iter().map(|param| param.ty).collect(), function.ret);

        let call_conv = self.env.clif.isa().default_call_conv();
        let shapes: Vec<Option<StructShape>> = sig.params.iter().zip(&declared).map(|(param, &ty)| (param.ty == CType::StructVal && !param.by_ref).then(|| self.struct_shape(ty, call_conv))).collect();
        let ret_shape = (sig.ret == CType::StructVal).then(|| self.struct_shape(ret, call_conv));

        let mut stack = Vec::new();
        let (mut values, owned, copies) = self.marshal_c_args(&sig, &declared, args, outs, &shapes, &mut stack)?;
        let sret = match &ret_shape {
            Some(shape) if shape.pass == StructPass::Memory => {
                let at = self.temp(shape.size.max(8));
                values.insert(0, self.address(at));
                Some(at)
            }
            _ => None,
        };
        let results = if sig.blocking { self.blocking_call(index, &sig, &values)? } else { self.direct_call(index, &sig, &values, &stack, &shapes, ret_shape.as_ref())? };
        self.unmarshal_c_outs(copies, &owned)?;
        if let Some(shape) = &ret_shape {
            self.take_struct(shape, &results, sret, inst.dest)?;
        } else if let Some(&result) = results.first() {
            self.take_c(sig.ret, ret, result, inst.dest, Some(inst.span))?;
        }
        Ok(())
    }

    fn struct_shape(&mut self, ty: TyId, call_conv: CallConv) -> StructShape {
        let id = self.env.types.id(ty);
        let size = self.env.types.table.layout(id).size;
        let mut leaves = Vec::new();
        self.leaves(id, 0, &mut leaves);
        StructShape { id, size, pass: struct_pass(is_win64(call_conv), size, &leaves) }
    }

    /// The machine values a by-value struct argument is passed as: its eightbytes, or the address of a copy.
    /// A System V struct in memory is also returned as its words, to follow the registers on the stack (`true`).
    fn struct_values(&mut self, arg: &Operand, shape: &StructShape) -> Result<(Vec<Value>, bool), CompileError> {
        let at = self.spill_as(arg, shape.id)?;
        if shape.pass == StructPass::Memory {
            if is_win64(self.env.clif.isa().default_call_conv()) {
                return Ok((vec![self.address(at)], false));
            }
            let words = (0..shape.size.div_ceil(8)).map(|word| self.load(types::I64, at.at(word * 8))).collect();
            return Ok((words, true));
        }
        let mut values = Vec::new();
        for (word, ty) in register_types(&shape.pass).into_iter().enumerate() {
            let bits = self.load(types::I64, at.at(word as u32 * 8));
            values.push(if ty == types::F64 { self.b.ins().bitcast(types::F64, MemFlags::new(), bits) } else { bits });
        }
        Ok((values, false))
    }

    /// Stores a by-value struct result, from its registers or from the hidden result slot, in the register.
    fn take_struct(&mut self, shape: &StructShape, results: &[Value], sret: Option<Addr>, dest: Option<RegId>) -> Result<(), CompileError> {
        let at = match sret {
            Some(at) => at,
            None => {
                let at = self.temp(16);
                for (word, &value) in results.iter().enumerate() {
                    self.store(value, at.at(word as u32 * 8));
                }
                at
            }
        };
        self.read_into(dest, at, shape.id)
    }

    /// Calls an `extern "C" fn` callback pointer from Mote code.
    pub(crate) fn call_c_callback(&mut self, inst: &Inst, callee: &Operand, fn_ty: &FnTy, args: &[Operand], outs: &[RegId]) -> Result<(), CompileError> {
        let sig = mote_semantics::callback_signature(self.env.program, fn_ty)
            .map_err(|_| internal("invalid extern \"C\" fn callback signature"))?;
        let declared: Vec<TyId> = fn_ty.params.iter().map(|p| p.ty).collect();
        let (values, owned, copies) = self.marshal_c_args(&sig, &declared, args, outs, &[], &mut Vec::new())?;
        let target = self.num_operand(callee, Num::Int { bits: 64, signed: false })?;
        let reference = self.b.import_signature(c_signature(&sig, self.env.clif.isa().default_call_conv()));
        let call = self.b.ins().call_indirect(reference, target, &values);
        let results = self.b.inst_results(call).to_vec();
        self.unmarshal_c_outs(copies, &owned)?;
        if let Some(&result) = results.first() {
            self.take_c(sig.ret, fn_ty.ret, result, inst.dest, Some(inst.span))?;
        }
        Ok(())
    }

    fn marshal_c_args(&mut self, sig: &NativeSig, declared: &[TyId], args: &[Operand], outs: &[RegId], shapes: &[Option<StructShape>], stack: &mut Vec<Value>) -> Result<CArgs, CompileError> {
        let mut values = Vec::new();
        let mut owned = Vec::new();
        let mut copies = Vec::new();
        let mut outs = outs.iter();
        for (index, ((param, &ty), arg)) in sig.params.iter().zip(declared).zip(args).enumerate() {
            if param.by_ref {
                let out = *outs.next().ok_or_else(|| internal("a var parameter with no result"))?;
                if param.ty == CType::FixedArray {
                    let (at, ptr, length) = self.fixed_array_pair(ty, arg)?;
                    values.push(ptr);
                    values.push(length);
                    copies.push(ByRef { out, ctype: param.ty, ty, at });
                } else if param.ty == CType::StructRef {
                    let id = self.env.types.id(ty);
                    let at = self.spill_as(arg, id)?;
                    values.push(self.address(at));
                    copies.push(ByRef { out, ctype: param.ty, ty, at });
                } else {
                    let converted = self.c_arguments(param.ty, ty, arg, &mut owned)?;
                    let at = self.temp(8);
                    self.store(converted[0], at);
                    values.push(self.address(at));
                    copies.push(ByRef { out, ctype: param.ty, ty, at });
                }
            } else if let Some(Some(shape)) = shapes.get(index) {
                let (words, deferred) = self.struct_values(arg, shape)?;
                if deferred { stack.extend(words) } else { values.extend(words) }
            } else {
                let converted = self.c_arguments(param.ty, ty, arg, &mut owned)?;
                values.extend(converted);
            }
        }
        Ok((values, owned, copies))
    }

    fn unmarshal_c_outs(&mut self, copies: Vec<ByRef>, owned: &[Value]) -> Result<(), CompileError> {
        for copy in copies {
            if matches!(copy.ctype, CType::FixedArray | CType::StructRef) {
                let id = self.env.types.id(copy.ty);
                self.read_into(Some(copy.out), copy.at, id)?;
            } else {
                let scalar = copy.ctype.scalars()[0];
                let value = self.load(clif_type(scalar), copy.at);
                self.take_c(copy.ctype, copy.ty, value, Some(copy.out), None)?;
            }
        }
        for &pointer in owned {
            self.native_helper(native::FREE, pointer, None);
        }
        Ok(())
    }

    /// A call of `mote_native`.
    fn native_helper(&mut self, code: u32, a: Value, b: Option<Value>) -> Value {
        let code = self.b.ins().iconst(types::I32, i64::from(code));
        let b = b.unwrap_or_else(|| self.b.ins().iconst(types::I64, 0));
        let call = self.func_ref(self.env.imports.native);
        let result = self.b.ins().call(call, &[self.context, code, a, b]);
        self.b.inst_results(result)[0]
    }

    /// The address of the external function at `index`, read from the table the loader fills.
    fn native_target(&mut self, index: usize) -> Result<Value, CompileError> {
        let slots = self.env.native_slots.ok_or_else(|| internal("external calls with no table"))?;
        let table = self.env.clif.declare_data_in_func(slots, self.b.func);
        let base = self.b.ins().symbol_value(types::I64, table);
        Ok(self.load(types::I64, Addr { base, offset: (index * 8) as i32 }))
    }

    /// Calls the function; the `stack` words of System V structs in memory follow the registers, which are padded to be full.
    fn direct_call(&mut self, index: usize, sig: &NativeSig, values: &[Value], stack: &[Value], shapes: &[Option<StructShape>], ret: Option<&StructShape>) -> Result<Vec<Value>, CompileError> {
        let target = self.native_target(index)?;
        let mut values = values.to_vec();
        if !stack.is_empty() {
            let (ints, sses) = register_use(values.iter().map(|&value| self.b.func.dfg.value_type(value)));
            if ints > SYSV_INT_REGS || sses > SYSV_SSE_REGS {
                return Err(internal("a struct in memory with more than six integer or eight floating-point arguments"));
            }
            for _ in ints..SYSV_INT_REGS {
                values.push(self.b.ins().iconst(types::I64, 0));
            }
            for _ in sses..SYSV_SSE_REGS {
                values.push(self.b.ins().f64const(0.0));
            }
            values.extend_from_slice(stack);
        }
        let reference = self.b.import_signature(call_signature(sig, self.env.clif.isa().default_call_conv(), shapes, ret));
        let call = self.b.ins().call_indirect(reference, target, &values);
        Ok(self.b.inst_results(call).to_vec())
    }

        fn blocking_call(&mut self, index: usize, sig: &NativeSig, values: &[Value]) -> Result<Vec<Value>, CompileError> {
        let thunk = *self.env.thunks.get(&index).ok_or_else(|| internal("a blocking extern fn with no thunk"))?;
        let buffer = self.temp(8 * values.len().max(1) as u32);
        for (position, &value) in values.iter().enumerate() {
            let bits = to_bits(&mut self.b, value);
            self.store(bits, buffer.at(8 * position as u32));
        }
        let reference = self.func_ref(thunk);
        let code = self.b.ins().func_addr(types::I64, reference);
        let at = self.address(buffer);
        let words = self.b.ins().iconst(types::I64, values.len().max(1) as i64);
        self.entry(self.env.imports.native_blocking, &[code, at, words]);
        let Some(&scalar) = sig.result_scalars().first() else { return Ok(Vec::new()) };
        let bits = self.load(types::I64, buffer);
        Ok(vec![from_bits(&mut self.b, bits, scalar)])
    }

    /// Spills a fixed-size array argument to a stack slot and returns its slot address, element pointer, and element count.
    fn fixed_array_pair(&mut self, ty: TyId, arg: &Operand) -> Result<(Addr, Value, Value), CompileError> {
        let id = self.env.types.id(ty);
        let at = self.spill_as(arg, id)?;
        let ptr = self.address(at);
        let count = match self.env.program.types.kind(ty) {
            TyKind::FixedArray(_, count) => count.as_u32().ok_or_else(|| internal("an unresolved fixed array length"))?,
            _ => return Err(internal("a fixed array C parameter that is not a fixed array")),
        };
        let length = self.b.ins().iconst(types::I64, i64::from(count));
        Ok((at, ptr, length))
    }

    /// The machine values an argument of the C type is passed as; a copy of a string is added to `owned` to be freed after the call.
    fn c_arguments(&mut self, ctype: CType, ty: TyId, arg: &Operand, owned: &mut Vec<Value>) -> Result<Vec<Value>, CompileError> {
        Ok(match ctype {
            CType::Void | CType::StringOut => return Err(internal("a parameter that is a result type")),
            CType::PortEnd => {
                let port = self.num_operand(arg, Num::Ref)?;
                self.entry(self.env.imports.port_ref, &[port]).to_vec()
            }
            CType::StringIn => {
                let string = self.num_operand(arg, Num::Ref)?;
                let copy = self.native_helper(native::IN, string, None);
                owned.push(copy);
                vec![copy]
            }
            CType::Array => {
                let array = self.num_operand(arg, Num::Ref)?;
                let length = self.load(types::I64, Addr { base: array, offset: LENGTH_OFFSET as i32 });
                let elements = self.b.ins().iadd_imm(array, i64::from(ELEMENTS_OFFSET));
                vec![elements, length]
            }
            CType::FixedArray => {
                let (_, ptr, length) = self.fixed_array_pair(ty, arg)?;
                vec![ptr, length]
            }
            CType::Pointer => {
                vec![self.num_operand(arg, Num::Int { bits: 64, signed: false })?]
            }
            CType::NullablePointer => {
                let id = self.env.types.id(ty);
                let at = self.spill_as(arg, id)?;
                let field = *self.env.types.table.get(id).variants.get(1).and_then(|variant| variant.fields.first()).ok_or_else(|| internal("a nullable pointer that is not an optional"))?;
                let tag = self.load(types::I64, at);
                let address = self.load(types::I64, at.at(field.offset));
                let none = self.b.ins().icmp_imm(IntCC::Equal, tag, 0);
                let zero = self.b.ins().iconst(types::I64, 0);
                vec![self.b.ins().select(none, zero, address)]
            }
            _ => {
                let value = self.operand(arg, ty)?.ok_or_else(|| internal("a number with no value"))?;
                vec![value]
            }
        })
    }

    /// Stores a value the callee gave in the register for its Mote type; a result faults for a null `Pointer` and a full heap.
    fn take_c(&mut self, ctype: CType, ty: TyId, value: Value, dest: Option<RegId>, result_of: Option<Span>) -> Result<(), CompileError> {
        match ctype {
            CType::Void => {}
            CType::StringOut => {
                let text = self.native_helper(native::OUT, value, None);
                let full = self.b.ins().icmp_imm(IntCC::Equal, text, 0);
                self.fault_if(full, FaultKind::MemoryLimit, result_of.unwrap_or_default());
                self.set(dest, Some(text));
            }
            CType::Pointer | CType::NullablePointer => {
                if let (CType::Pointer, Some(span)) = (ctype, result_of) {
                    let null = self.b.ins().icmp_imm(IntCC::Equal, value, 0);
                    self.fault_if(null, FaultKind::NullPointer, span);
                }
                let dest = dest.ok_or_else(|| internal("a pointer with no register"))?;
                if ctype == CType::NullablePointer {
                    let at = self.reg_addr(dest)?;
                    let id = self.reg_type(dest);
                    let field = *self.env.types.table.get(id).variants.get(1).and_then(|variant| variant.fields.first()).ok_or_else(|| internal("a nullable pointer that is not an optional"))?;
                    let present = self.b.ins().icmp_imm(IntCC::NotEqual, value, 0);
                    let tag = self.b.ins().uextend(types::I64, present);
                    self.store(tag, at);
                    self.store(value, at.at(field.offset));
                } else {
                    self.set(Some(dest), Some(value));
                }
            }
            _ => {
                let value = if ty == TyId::BOOL { self.b.ins().icmp_imm(IntCC::NotEqual, value, 0) } else { value };
                self.set(dest, Some(value));
            }
        }
        Ok(())
    }
}

/// Defines a C-ABI trampoline for a stateless `extern "C" fn` callback.
pub(crate) fn define_callback_trampoline(
    b: &mut FunctionBuilder,
    types: &TypeMap,
    fn_ty: &FnTy,
    native_sig: &NativeSig,
    target_fn: &IrFunction,
    target_ref: FuncRef,
    current_ctx_ref: FuncRef,
) -> Result<(), CompileError> {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    b.seal_block(entry);
    let c_params = b.block_params(entry).to_vec();

    let ctx_call = b.ins().call(current_ctx_ref, &[]);
    let ctx = b.inst_results(ctx_call)[0];

    let arg_ids: Vec<TypeId> = target_fn.params.iter().map(|&p| types.id(target_fn.regs[p].ty)).collect();
    let ret_id = types.id(target_fn.ret);
    let mote_abi = closure_signature(&types.table, &arg_ids, ret_id);

    let mut call_args = vec![ctx];
    let sret_slot = if mote_abi.result_in_memory {
        let size = types.table.layout(ret_id).size.div_ceil(8).max(1) * 8;
        let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, size, 3));
        call_args.push(b.ins().stack_addr(types::I64, slot, 0));
        Some(slot)
    } else {
        None
    };
    call_args.push(b.ins().iconst(types::I64, 0));

    let mut by_refs: Vec<(usize, Value, CType, TyId)> = Vec::new();
    for (i, (c_param, fn_param)) in native_sig.params.iter().zip(&fn_ty.params).enumerate() {
        let mote_id = arg_ids[i];
        let c_val = c_params[i];
        if c_param.by_ref {
            by_refs.push((i, c_val, c_param.ty, fn_param.ty));
            if c_param.ty == CType::NullablePointer {
                let ptr = b.ins().load(types::I64, MemFlags::new(), c_val, 0);
                let not_null = b.ins().icmp_imm(IntCC::NotEqual, ptr, 0);
                let tag = b.ins().uextend(types::I64, not_null);
                call_args.push(tag);
                call_args.push(ptr);
            } else if c_param.ty == CType::StructRef {
                match passing(&types.table, mote_id) {
                    Passing::Registers(_) => load_leaves_at(b, &types.table, mote_id, c_val, 0, &mut call_args),
                    Passing::Memory => {
                        let size = types.table.layout(mote_id).size;
                        let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, size.div_ceil(8).max(1) * 8, 3));
                        for byte in 0..size {
                            let v = b.ins().load(types::I8, MemFlags::new(), c_val, byte as i32);
                            b.ins().stack_store(v, slot, byte as i32);
                        }
                        call_args.push(b.ins().stack_addr(types::I64, slot, 0));
                    }
                }
            } else {
                let scalar = c_param.ty.scalars()[0];
                let loaded = b.ins().load(clif_type(scalar), MemFlags::new(), c_val, 0);
                let val = if fn_param.ty == TyId::BOOL { b.ins().icmp_imm(IntCC::NotEqual, loaded, 0) } else { loaded };
                call_args.push(val);
            }
        } else if c_param.ty == CType::NullablePointer {
            let not_null = b.ins().icmp_imm(IntCC::NotEqual, c_val, 0);
            let tag = b.ins().uextend(types::I64, not_null);
            call_args.push(tag);
            call_args.push(c_val);
        } else if fn_param.ty == TyId::BOOL {
            call_args.push(b.ins().icmp_imm(IntCC::NotEqual, c_val, 0));
        } else {
            call_args.push(c_val);
        }
    }

    let mut out_places: Vec<(usize, u32, TypeId)> = Vec::new();
    let mut out_total = 0u32;
    for &p in &target_fn.out_params {
        let id = types.id(target_fn.regs[target_fn.params[p]].ty);
        let layout = types.table.layout(id);
        let offset = align_up(out_total, layout.align);
        out_places.push((p, offset, id));
        out_total = offset + layout.size;
    }
    let out_slot = (!out_places.is_empty()).then(|| {
        let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, out_total.div_ceil(8).max(1) * 8, 3));
        call_args.push(b.ins().stack_addr(types::I64, slot, 0));
        slot
    });

    let call = b.ins().call(target_ref, &call_args);
    let results = b.inst_results(call).to_vec();

    if let Some(out_slot) = out_slot {
        for (param_idx, c_ptr, ctype, ty) in by_refs {
            let Some(&(_, offset, id)) = out_places.iter().find(|&&(p, _, _)| p == param_idx) else { continue };
            if ctype == CType::NullablePointer {
                let tag = b.ins().stack_load(types::I64, out_slot, offset as i32);
                let field_offset = types.table.get(id).variants[1].fields[0].offset;
                let ptr = b.ins().stack_load(types::I64, out_slot, (offset + field_offset) as i32);
                let none = b.ins().icmp_imm(IntCC::Equal, tag, 0);
                let zero = b.ins().iconst(types::I64, 0);
                let res = b.ins().select(none, zero, ptr);
                emit_store(b, res, Addr { base: c_ptr, offset: 0 });
            } else if ctype == CType::StructRef {
                let size = types.table.layout(id).size;
                for byte in 0..size {
                    let v = b.ins().stack_load(types::I8, out_slot, (offset + byte) as i32);
                    emit_store(b, v, Addr { base: c_ptr, offset: byte as i32 });
                }
            } else {
                let scalar = ctype.scalars()[0];
                let val = b.ins().stack_load(clif_type(scalar), out_slot, offset as i32);
                let out_val = if ty == TyId::BOOL { b.ins().uextend(types::I8, val) } else { val };
                emit_store(b, out_val, Addr { base: c_ptr, offset: 0 });
            }
        }
    }

    let _ = sret_slot;
    match native_sig.ret {
        CType::Void => {
            b.ins().return_(&[]);
        }
        CType::NullablePointer => {
            let none = b.ins().icmp_imm(IntCC::Equal, results[0], 0);
            let zero = b.ins().iconst(types::I64, 0);
            let ptr = b.ins().select(none, zero, results[1]);
            b.ins().return_(&[ptr]);
        }
        _ => {
            let val = if fn_ty.ret == TyId::BOOL { b.ins().uextend(types::I8, results[0]) } else { results[0] };
            b.ins().return_(&[val]);
        }
    }
    Ok(())
}
