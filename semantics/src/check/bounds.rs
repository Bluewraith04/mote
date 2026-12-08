use mote_base::{Id, Span};
use mote_syntax as ast;

use super::FnCx;
use crate::cx::Cx;
use crate::defs::{Bound, DefId, DefKind, Payload, Receiver};
use crate::types::{GenericArg, TyId, TyKind};

impl Cx<'_> {
    /// The bounds on the generic parameters of a struct, class or enum.
    pub(crate) fn type_bounds(&self, def: DefId) -> Vec<Vec<Bound>> {
        match &self.program.defs[def].kind {
            DefKind::Record(record) => record.generics.iter().map(|param| param.bounds().to_vec()).collect(),
            DefKind::Enum(en) => en.generics.iter().map(|param| param.bounds().to_vec()).collect(),
            DefKind::Trait(item) => item.generics.iter().map(|param| param.bounds().to_vec()).collect(),
            _ => Vec::new(),
        }
    }

    /// Reports a type argument, at any depth, that does not meet the bounds of its parameter.
    pub(crate) fn check_type_bounds(&mut self, f: &FnCx, ty: TyId, span: Span) {
        match self.program.types.kind(ty).clone() {
            TyKind::Builtin { args, .. } => {
                for arg in args {
                    self.check_type_bounds(f, arg, span);
                }
            }
            TyKind::Adt { def, args } => {
                let bounds = self.type_bounds(def);
                for (arg, bound) in args.iter().zip(&bounds) {
                    if let GenericArg::Type(arg_ty) = arg {
                        self.check_bounds(f, *arg_ty, bound, &args, span);
                    }
                }
                for arg in args {
                    if let GenericArg::Type(arg_ty) = arg {
                        self.check_type_bounds(f, arg_ty, span);
                    }
                }
            }
            TyKind::Tuple(items) | TyKind::Union(items) => {
                for item in items {
                    self.check_type_bounds(f, item, span);
                }
            }
            TyKind::Array(element) | TyKind::FixedArray(element, _) | TyKind::Optional(element) => self.check_type_bounds(f, element, span),
            TyKind::Function(function) => {
                for param in &function.params {
                    self.check_type_bounds(f, param.ty, span);
                }
                self.check_type_bounds(f, function.ret, span);
            }
            TyKind::TraitObj { trait_def, args, .. } => {
                let bounds = self.type_bounds(trait_def);
                for (arg, bound) in args.iter().zip(&bounds) {
                    if let GenericArg::Type(arg_ty) = arg {
                        self.check_bounds(f, *arg_ty, bound, &args, span);
                    }
                }
                for arg in args {
                    if let GenericArg::Type(arg_ty) = arg {
                        self.check_type_bounds(f, arg_ty, span);
                    }
                }
                self.check_trait_object_safe(trait_def, span);
            }
            _ => {}
        }
    }

    fn check_trait_object_safe(&mut self, trait_def: DefId, span: Span) {
        let DefKind::Trait(item) = &self.program.defs[trait_def].kind else { return };
        let trait_name = self.text(self.program.defs[trait_def].name);
        let methods = item.methods.clone();
        for method in methods {
            let Some(func) = self.program.defs[method].function() else { continue };
            let m_name = self.text(self.program.defs[method].name);
            if func.receiver == Receiver::None {
                self.error(span, format!("trait `{trait_name}` cannot be made into `dyn`: method `{m_name}` has no `self` receiver"));
                return;
            }
            if !func.generics.is_empty() {
                self.error(span, format!("trait `{trait_name}` cannot be made into `dyn`: method `{m_name}` has generic parameters"));
                return;
            }
            let uses_self = |ty: TyId| self.program.types.any(ty, &|k| matches!(k, TyKind::Param { index: 0, .. }));
            if func.params.iter().any(|p| uses_self(p.ty)) || uses_self(func.ret) {
                self.error(span, format!("trait `{trait_name}` cannot be made into `dyn`: method `{m_name}` uses `Self`"));
                return;
            }
        }
    }

    /// A type written in a body, with its type arguments checked against their bounds.
    pub(crate) fn written_type(&mut self, f: &mut FnCx, written: Id<ast::Type>) -> TyId {
        let scope = f.scope.clone();
        let ty = self.lower_type_with(&scope, Some(f), written);
        let span = self.ast(f.module)[written].span;
        self.check_type_bounds(f, ty, span);
        ty
    }

    /// Checks the types in every signature, field and variant.
    pub(crate) fn check_declared_bounds(&mut self) {
        let defs: Vec<DefId> = self.program.defs.iter().map(|(id, _)| id).collect();
        for def in defs {
            let (module, span) = (self.program.defs[def].module, self.program.defs[def].span);
            let mut types: Vec<(TyId, Span)> = Vec::new();
            match &self.program.defs[def].kind {
                DefKind::Function(function) => {
                    types.extend(function.params.iter().map(|param| (param.ty, span)));
                    types.push((function.ret, span));
                }
                DefKind::Record(record) => types.extend(record.fields.iter().map(|field| (field.ty, field.span))),
                DefKind::Enum(en) => {
                    for variant in &en.variants {
                        match &variant.payload {
                            Payload::Unit => {}
                            Payload::Tuple(items) => types.extend(items.iter().map(|&ty| (ty, variant.span))),
                            Payload::Struct(fields) => types.extend(fields.iter().map(|field| (field.ty, field.span))),
                        }
                    }
                }
                _ => continue,
            }
            if types.is_empty() {
                continue;
            }
            let scope = self.scope_for(def);
            let mut f = FnCx::new(module, scope, TyId::ERROR);
            f.bounds = match &self.program.defs[def].kind {
                DefKind::Function(_) => self.param_bounds(def),
                _ => self.type_bounds(def),
            };
            for (ty, span) in types {
                self.check_type_bounds(&f, ty, span);
            }
        }
    }
}
