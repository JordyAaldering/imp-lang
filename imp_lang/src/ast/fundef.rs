use super::*;

pub struct Fundef<'ast, Ast: Invariant> {
    pub name: String,
    pub ret_type: Type,
    pub args: Vec<Farg>,
    pub shape_prelude: Vec<Assign<'ast, Ast>>,
    pub shape_facts: ShapeFacts,
    /// Variables declared in this function.
    ///
    /// Non-owning: the [`VarInfo`] values themselves live in the phase's [`Scope`].
    pub decs: Vec<&'ast VarInfo<'ast, Ast>>,
    pub body: Body<'ast, Ast>,
}

impl<'ast, Ast: Invariant> Clone for Fundef<'ast, Ast> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            ret_type: self.ret_type.clone(),
            args: self.args.clone(),
            shape_prelude: self.shape_prelude.clone(),
            shape_facts: self.shape_facts.clone(),
            decs: self.decs.clone(),
            body: self.body.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Farg {
    pub id: String,
    pub ty: Type,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BaseSignature {
    pub base_types: Vec<BaseType>,
}

impl<'ast, Ast: Invariant> Fundef<'ast, Ast> {
    pub fn signature(&self) -> BaseSignature {
        BaseSignature {
            base_types: self
                .args
                .iter()
                .map(|arg| arg.ty.basetype.clone())
                .collect(),
        }
    }
}

impl fmt::Display for Farg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.id, self.ty)
    }
}

impl fmt::Display for BaseSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let types: Vec<_> = self.base_types.iter().map(BaseType::to_string).collect();
        write!(f, "({})", types.join(", "))
    }
}
