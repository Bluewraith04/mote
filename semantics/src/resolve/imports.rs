use std::collections::HashSet;

use mote_base::{Diagnostic, Id, Span, Symbol};
use mote_syntax as ast;
use mote_syntax::{Import, ItemKind};

use crate::cx::Cx;
use crate::defs::{ModuleId, Resolved};
use crate::ide::RefTarget;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Open,
    Done,
}

/// A depth-first walk over the import graph, dependencies first.
struct Walk {
    state: Vec<Visit>,
    stack: Vec<usize>,
    order: Vec<usize>,
}

type Edges = Vec<Vec<(Id<ast::Item>, usize, bool)>>;

fn can_reach(adj: &[Vec<usize>], start: usize, goal: usize) -> bool {
    let mut visited = vec![false; adj.len()];
    let mut stack = vec![start];
    while let Some(cur) = stack.pop() {
        if !visited[cur] {
            visited[cur] = true;
            for &next in &adj[cur] {
                if next == goal {
                    return true;
                }
                if !visited[next] {
                    stack.push(next);
                }
            }
        }
    }
    false
}

impl Cx<'_> {
    /// Fills each module's scope and exports from its imports; a cycle is reported and its closing import skipped.
    pub(super) fn imports(&mut self) {
        let edges = self.import_edges();
        let mut walk = Walk { state: vec![Visit::New; edges.len()], stack: Vec::new(), order: Vec::new() };
        for index in 0..edges.len() {
            if walk.state[index] == Visit::New {
                self.visit(index, &edges, &mut walk);
            }
        }
        for index in walk.order {
            self.bind_imports(index);
        }
    }

    fn import_edges(&mut self) -> Edges {
        let base_adj: Vec<Vec<usize>> = (0..self.ids.len())
            .map(|index| {
                let ast = self.ast(self.ids[index]);
                ast.root
                    .iter()
                    .filter(|&&item| matches!(ast[item].kind, ItemKind::Import(_)))
                    .filter_map(|&item| {
                        let target = self.imports[index].get(&item)?;
                        target.module.or(target.parent.map(|(p, _)| p))
                    })
                    .collect()
            })
            .collect();
        (0..self.ids.len())
            .map(|index| {
                let ast = self.ast(self.ids[index]);
                let mut list = Vec::new();
                for &item in &ast.root {
                    if !matches!(ast[item].kind, ItemKind::Import(_)) {
                        continue;
                    }
                    let Some(&target) = self.imports[index].get(&item) else { continue };
                    match (target.module, target.parent) {
                        (Some(m), None) => list.push((item, m, false)),
                        (None, Some((p, _))) => list.push((item, p, false)),
                        (Some(m), Some((p, _))) => {
                            if p == index || can_reach(&base_adj, p, index) {
                                self.skip_parent.insert((index, item));
                                list.push((item, m, false));
                            } else {
                                list.push((item, p, true));
                                if m != p {
                                    list.push((item, m, false));
                                }
                            }
                        }
                        (None, None) => {}
                    }
                }
                list
            })
            .collect()
    }

    fn visit(&mut self, index: usize, edges: &Edges, walk: &mut Walk) {
        walk.state[index] = Visit::Open;
        walk.stack.push(index);
        for &(item, target, is_optional_parent) in &edges[index] {
            match walk.state[target] {
                Visit::New => self.visit(target, edges, walk),
                Visit::Open => {
                    if is_optional_parent {
                        self.skip_parent.insert((index, item));
                    } else {
                        let start = walk.stack.iter().position(|&member| member == target).expect("an open module is on the stack");
                        let mut names: Vec<String> = walk.stack[start..].iter().map(|&member| self.module_name(self.ids[member])).collect();
                        names.push(self.module_name(self.ids[target]));
                        let span = self.ast(self.ids[index])[item].span;
                        self.error(span, format!("circular import {}", names.join(" -> ")));
                        self.cut.insert((index, item));
                    }
                }
                Visit::Done => {}
            }
        }
        walk.stack.pop();
        walk.state[index] = Visit::Done;
        walk.order.push(index);
    }

    fn bind_imports(&mut self, index: usize) {
        let module = self.ids[index];
        let ast = self.ast(module);
        let mut globs = Vec::new();
        for &item_id in &ast.root {
            let item = &ast[item_id];
            let ItemKind::Import(import) = &item.kind else { continue };
            if self.cut.contains(&(index, item_id)) {
                continue;
            }
            let Some(&target) = self.imports[index].get(&item_id) else { continue };
            match import {
                Import::Module { path, alias } => {
                    let mut resolved_via_parent = false;
                    if let Some((parent_idx, matched)) = target.parent
                        && !self.skip_parent.contains(&(index, item_id))
                        && matched < path.segments.len()
                    {
                        let parent_mod = self.ids[parent_idx];
                        let mut cur = Resolved::Module(parent_mod);
                        let mut prev_seg = path.segments[matched - 1];
                        let mut steps = Vec::with_capacity(path.segments.len() - matched);
                        let mut ok = true;
                        let mut errored = false;
                        for &seg in &path.segments[matched..] {
                            match cur {
                                Resolved::Module(cur_mod) => {
                                    match self.program.modules[cur_mod].exports.get(&seg.name).copied() {
                                        Some(next) => {
                                            steps.push((seg.span, next));
                                            cur = next;
                                            prev_seg = seg;
                                        }
                                        None => {
                                            ok = false;
                                            if target.module.is_none() {
                                                self.missing_name(cur_mod, seg);
                                                errored = true;
                                            }
                                            break;
                                        }
                                    }
                                }
                                Resolved::Def(_) => {
                                    ok = false;
                                    if target.module.is_none() {
                                        self.error(seg.span, format!("`{}` is not a module", self.text(prev_seg.name)));
                                        errored = true;
                                    }
                                    break;
                                }
                            }
                        }
                        if errored {
                            continue;
                        }
                        if ok {
                            let mod_span = Span::new(path.span.start, path.segments[matched - 1].span.end);
                            self.record_ref(mod_span, RefTarget::Module(parent_mod));
                            for (seg_span, res) in steps {
                                let rt = match res {
                                    Resolved::Def(d) => RefTarget::Def(d),
                                    Resolved::Module(m) => RefTarget::Module(m),
                                };
                                self.record_ref(seg_span, rt);
                            }
                            let final_rt = match cur {
                                Resolved::Def(d) => RefTarget::Def(d),
                                Resolved::Module(m) => RefTarget::Module(m),
                            };
                            if let Some(a) = alias {
                                self.record_ref(a.span, final_rt);
                            }
                            let Some(name) = alias.or(path.segments.last().copied()) else { continue };
                            self.bind(module, name.name, cur, name.span, item.is_pub);
                            resolved_via_parent = true;
                        }
                    }
                    if resolved_via_parent {
                        continue;
                    }
                    let Some(mod_idx) = target.module else { continue };
                    let target_mod = self.ids[mod_idx];
                    self.record_ref(path.span, RefTarget::Module(target_mod));
                    let Some(name) = alias.or(path.segments.last().copied()) else { continue };
                    if let Some(a) = alias {
                        self.record_ref(a.span, RefTarget::Module(target_mod));
                    }
                    self.bind(module, name.name, Resolved::Module(target_mod), name.span, item.is_pub);
                }
                Import::Names { from, names } => {
                    let Some(mod_idx) = target.module else { continue };
                    let target = self.ids[mod_idx];
                    self.record_ref(from.span, RefTarget::Module(target));
                    for entry in names {
                        let name = entry.alias.unwrap_or(entry.name);
                        match self.program.modules[target].exports.get(&entry.name.name).copied() {
                            Some(resolved) => {
                                let rt = match resolved {
                                    Resolved::Def(d) => RefTarget::Def(d),
                                    Resolved::Module(m) => RefTarget::Module(m),
                                };
                                self.record_ref(entry.name.span, rt);
                                if let Some(a) = entry.alias {
                                    self.record_ref(a.span, rt);
                                }
                                self.bind(module, name.name, resolved, name.span, item.is_pub);
                            }
                            None => self.missing_name(target, entry.name),
                        }
                    }
                }
                Import::Glob { from } => {
                    let Some(mod_idx) = target.module else { continue };
                    let target = self.ids[mod_idx];
                    self.record_ref(from.span, RefTarget::Module(target));
                    globs.push((target, item.is_pub, item.span));
                }
            }
        }
        self.bind_globs(module, &globs);
    }

    pub(crate) fn missing_name(&mut self, target: ModuleId, name: ast::Ident) {
        let message = if self.program.modules[target].scope.contains_key(&name.name) {
            format!("`{}` is private in {}", self.text(name.name), self.module_name(target))
        } else {
            format!("no `{}` in {}", self.text(name.name), self.module_name(target))
        };
        self.error(name.span, message);
    }

    /// Adds the names of `{ * }` imports; a module's own and explicitly imported names win.
    fn bind_globs(&mut self, module: ModuleId, globs: &[(ModuleId, bool, Span)]) {
        let index = module.index();
        let mut from_glob: HashSet<Symbol> = HashSet::new();
        for &(target, public, span) in globs {
            let mut names: Vec<(Symbol, Resolved)> = self.program.modules[target].exports.iter().map(|(&name, &resolved)| (name, resolved)).collect();
            names.sort_by(|a, b| self.interner.resolve(a.0).cmp(self.interner.resolve(b.0)));
            for (name, resolved) in names {
                match self.program.modules[module].scope.get(&name).copied() {
                    None => {
                        self.program.modules[module].scope.insert(name, resolved);
                        self.bound_at[index].insert(name, span);
                        from_glob.insert(name);
                    }
                    Some(_) if !from_glob.contains(&name) => continue,
                    Some(existing) if existing == resolved => {}
                    Some(_) => {
                        let first = self.bound_at[index][&name];
                        let message = format!("`{}` comes from two glob imports", self.text(name));
                        self.sink.emit(Diagnostic::error(message, span).label(first, "first imported here"));
                        continue;
                    }
                }
                if public {
                    self.program.modules[module].exports.insert(name, resolved);
                }
            }
        }
    }
}
