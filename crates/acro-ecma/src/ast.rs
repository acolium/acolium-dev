//! Syntax tree for the supported subset. It lives only while one script is compiled.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub type Name = Rc<str>;

/// A range of byte offsets into the source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceSpan {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    /// Byte offset, which tells where an error is and whether a reference follows its lexical
    /// declaration.
    pub offset: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Exp,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    In,
    InstanceOf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOp {
    And,
    Or,
    Nullish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Plus,
    Not,
    BitNot,
    TypeOf,
    Void,
    Delete,
}

#[derive(Debug)]
pub enum PropKey {
    Named(Name),
    Computed(Expr),
    /// `...source` in an object literal, whose own enumerable properties the literal copies.
    Spread,
    /// `#name` in a class body. The name keeps its `#`, which no identifier can contain.
    Private(Name),
}

/// The key of a class field definition, as the instance or static initializer defines it.
#[derive(Debug, Clone)]
pub enum FieldKey {
    Named(Name),
    /// The hidden binding that holds a computed key, evaluated once when the class is defined.
    Computed(Name),
    /// A private name, whose hidden binding holds its private key.
    Private(Name),
}

/// The kind of a private method or accessor, which sets how it is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivateElementKind {
    Method,
    Getter,
    Setter,
}

impl PrivateElementKind {
    /// The kind of a private class member, from its value: an accessor's value is an
    /// `Expr::Accessor`.
    #[must_use]
    pub fn of(value: &Expr) -> Self {
        match value {
            Expr::Accessor { setter: true, .. } => Self::Setter,
            Expr::Accessor { .. } => Self::Getter,
            _ => Self::Method,
        }
    }
}

/// The hidden binding that holds a private method or accessor until the instance initializer
/// installs it. The `#` in `name` keeps the binding out of reach of user code.
pub fn private_element_name(kind: PrivateElementKind, name: &str) -> Name {
    match kind {
        PrivateElementKind::Method => Rc::from(format!("%{name}")),
        PrivateElementKind::Getter => Rc::from(format!("%get{name}")),
        PrivateElementKind::Setter => Rc::from(format!("%set{name}")),
    }
}

/// The hidden binding that holds the key of the `index`th computed field of a class.
pub fn computed_field_name(index: usize) -> Name {
    Rc::from(format!("%key{index}"))
}

/// A class body, in source order. Its constructor is one of the members, so every walker over
/// the members also visits the constructor's body.
#[derive(Debug)]
pub struct ClassNode {
    /// The `extends` expression, if the class has a heritage.
    pub heritage: Option<Box<Expr>>,
    pub members: Vec<ClassMember>,
    /// The class's own name, which its body binds. Absent for an anonymous class expression.
    pub name: Option<Name>,
    /// The decorators of the class, in source order.
    pub decorators: Vec<Expr>,
}

impl ClassNode {
    /// Whether the class or any of its members is decorated, which compiles it on the path that
    /// applies decorators.
    #[must_use]
    pub fn is_decorated(&self) -> bool {
        !self.decorators.is_empty()
            || self
                .members
                .iter()
                .any(|member| !member.decorators.is_empty())
    }
}

#[derive(Debug)]
pub struct ClassMember {
    pub is_static: bool,
    pub kind: ClassMemberKind,
    pub key: PropKey,
    /// `Expr::Function` for the constructor and for methods, `Expr::Accessor` for accessors.
    pub value: Expr,
    /// The decorators of the member, in source order.
    pub decorators: Vec<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassMemberKind {
    Constructor,
    Method,
    Accessor,
    /// A field, as parsed. `class_tail` moves its initializer into an initializer function and
    /// keeps the member for its computed key, so its value is `Expr::Hole`.
    Field,
    /// A `static { ... }` block, as parsed. `class_tail` moves its body into the static
    /// initializer, so it never reaches the compiler.
    StaticBlock,
    /// The instance or static initializer that `class_tail` builds from the fields and static
    /// blocks. Its value is an `Expr::Function`.
    Initializer,
    /// An `accessor` field, as parsed. `class_tail` expands it into a private storage field, a
    /// getter and a setter, so it never reaches the compiler.
    AutoAccessor,
    /// The computed key of an expanded `accessor` field, evaluated once in class-body order into
    /// the hidden binding its value names (an `Expr::Ident`), which its getter and setter read.
    ComputedKey,
}

/// The class binding prefix of the record of a decorated field or auto-accessor, followed by
/// its index among them.
pub const DECORATED_FIELD: &str = "%decorated";
/// The class binding of the extra initializers of decorated instance methods.
pub const DECORATED_INSTANCE_EXTRA: &str = "%instance-extra";
/// The class binding of the extra initializers of decorated static methods.
pub const DECORATED_STATIC_EXTRA: &str = "%static-extra";

/// The engine-internal functions that the code of a decorated class calls
/// (`Instr::LdaIntrinsic`). Each takes its operands as arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Intrinsic {
    /// `(records, kind, flags, key, name, value, second, ...decorators)`: appends the record of a
    /// class element to `records` and returns it.
    AddElement,
    /// `(constructor, prototype, records)`: applies the decorators of every element in the
    /// order of ClassDefinitionEvaluation, defines the public methods and accessors, and returns
    /// the array of the instance and the static method extra initializers.
    DecorateElements,
    /// `(constructor, name, extraInitializers, ...decorators)`: applies the class decorators and
    /// returns the class.
    DecorateClass,
    /// `(receiver, initializers)`: calls each function of the array with the receiver.
    RunInitializers,
    /// `(receiver, record, value)`: the initial value of a decorated field or accessor, passed
    /// through the initializers its decorators returned.
    InitializeField,
    /// `(receiver, record)`: runs the extra initializers of a decorated field or accessor.
    RunFieldInitializers,
}

impl Intrinsic {
    pub const ALL: [Self; 6] = [
        Self::AddElement,
        Self::DecorateElements,
        Self::DecorateClass,
        Self::RunInitializers,
        Self::InitializeField,
        Self::RunFieldInitializers,
    ];
}

/// The pattern and flags of a regular expression literal, as written.
#[derive(Debug)]
pub struct TemplateLiteral {
    pub quasis: Vec<Rc<[u16]>>,
    pub substitutions: Vec<Expr>,
}

/// A tagged template: the tag is called with the template object and then the substitutions.
/// A cooked string is `None` when its chunk has an invalid escape.
#[derive(Debug)]
pub struct TaggedTemplate {
    pub tag: Expr,
    pub pos: Pos,
    pub cooked: Vec<Option<Rc<[u16]>>>,
    pub raw: Vec<Rc<[u16]>>,
    pub substitutions: Vec<Expr>,
}

#[derive(Debug)]
pub struct RegExpLiteral {
    pub pattern: Rc<[u16]>,
    pub flags: Rc<[u16]>,
}

#[derive(Debug)]
pub enum Expr {
    Number(f64),
    /// A BigInt literal, as decimal digits.
    BigInt(Box<str>),
    /// Cooked units and whether the source was the exact unescaped strict directive spelling.
    Str(Rc<[u16]>, bool),
    /// A regular expression literal, boxed so the expression stays small.
    RegExp(Rc<RegExpLiteral>),
    Bool(bool),
    Null(Pos),
    This(Pos),
    /// `yield` or `yield value` inside a generator body.
    Yield(Option<Box<Expr>>),
    /// A literal that spells a legacy octal form, which strict code may not contain.
    Sloppy(Box<Expr>),
    /// `yield* operand`, which delegates to the iterator of the operand.
    YieldStar(Box<Expr>),
    /// `object.#name`, which reads the private member of `object` and fails when it has none.
    PrivateMember(Box<(Expr, Name)>),
    /// `#name`, which is only valid as the left operand of `in`.
    PrivateName(Name),
    /// A class field's definition inside an initializer: it defines `value` on `this`.
    InitField(Box<(FieldKey, Expr)>),
    /// Runs the instance initializer of the class of the running constructor on `this`.
    InitFields,
    /// An engine-internal function that the code of a decorated class calls.
    Intrinsic(Intrinsic),
    /// Installs the private method or accessor `name` (the first name) on `this`, from the hidden
    /// binding that holds it (the second name).
    InitPrivate(Box<(PrivateElementKind, Name, Name)>),
    /// Calls the function with `this` as its receiver, as a static block runs.
    InvokeStatic(Box<Expr>),
    /// `[a, b.c] = value` or `({x} = value)`, which assigns the value to the pattern.
    DestructuringAssign {
        pattern: Box<Pattern>,
        value: Box<Expr>,
    },
    /// A template literal without a tag: its text chunks, and the substitutions between them.
    Template(Box<TemplateLiteral>),
    /// A tagged template call, which is compiled as a call of `tag` with the template object.
    TaggedTemplate(Box<TaggedTemplate>),
    /// The template object of the tagged template site with this index in its function.
    TemplateObject(u32),
    /// `await value` inside an async body.
    Await(Box<Expr>),
    /// A getter or a setter, which only an object literal's property value can be.
    Accessor {
        setter: bool,
        function: Rc<FunctionNode>,
    },
    Ident(Name, Pos),
    /// An array literal. The flag is set when its last element is a rest element followed by a comma,
    /// which an expression allows and an assignment pattern does not.
    Array(Box<[Expr]>, bool),
    /// `...value` in an array literal or an argument list.
    Spread(Box<Expr>),
    /// `super(...args)`, which constructs the parent of a derived class.
    SuperCall(Box<SuperCall>),
    /// `super.name` or `super[key]`: the key is a string expression.
    SuperMember(Box<Expr>, Pos),
    /// `new.target`.
    NewTarget(Pos),
    /// An elision in an array literal, which creates a hole rather than an element.
    Hole,
    /// An object literal. The flag is set for a trailing `...rest,`, as for `Array`.
    Object(Box<[(PropKey, Expr)]>, bool),
    Class(Box<ClassNode>),
    Function(Rc<FunctionNode>),
    Unary(UnaryOp, Box<Expr>),
    Update {
        increment: bool,
        prefix: bool,
        target: Box<Expr>,
    },
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Logical(LogicOp, Box<Expr>, Box<Expr>),
    Conditional(Box<(Expr, Expr, Expr)>),
    Assign {
        op: Option<BinOp>,
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// `target &&= value`, `||=` or `??=`, which assigns only when the operator does not keep the
    /// target's value.
    LogicalAssign {
        op: LogicOp,
        target: Box<Expr>,
        value: Box<Expr>,
    },
    Sequence(Box<[Expr]>),
    Member(Box<(Expr, Name)>),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<CallExpr>),
    /// `object?.name`, which ends its optional chain when `object` is nullish.
    OptMember(Box<(Expr, Name)>),
    /// `object?.[key]`.
    OptIndex(Box<Expr>, Box<Expr>),
    /// `object?.#name`.
    OptPrivateMember(Box<(Expr, Name)>),
    /// `callee?.(args)`.
    OptCall(Box<CallExpr>),
    /// An optional chain. A nullish link anywhere in it makes the whole chain undefined.
    Chain(Box<Expr>),
    New(Box<CallExpr>),
}

// Syntax-tree size bounds the peak memory of compiling a script; large variants are boxed.
const _: () = assert!(core::mem::size_of::<Expr>() <= 24);
const _: () = assert!(core::mem::size_of::<Stmt>() <= 40);

/// Callee and arguments of a call or `new`, boxed so they do not widen every `Expr`.
#[derive(Debug)]
pub struct CallExpr {
    pub callee: Expr,
    pub args: Vec<Expr>,
    pub pos: Pos,
    /// For a call of the identifier `eval`, which may be a direct eval: what the eval code may
    /// use where the call is.
    pub eval: Option<EvalContext>,
}

/// What the code of a direct eval may use, decided by the code around the call (ECMA-262
/// 19.2.1.1 PerformEval steps 6-7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvalContext {
    /// Inside a non-arrow function: `new.target`.
    pub new_target: bool,
    /// Inside a method: `super.name`.
    pub super_property: bool,
    /// Inside a derived class constructor: `super(...)`.
    pub super_call: bool,
    /// Inside a class field initializer, where `arguments` is an early error.
    pub no_arguments: bool,
}

/// The arguments of `super(...)`, which the derived constructor passes to its parent.
#[derive(Debug)]
pub struct SuperCall {
    pub args: Vec<Expr>,
    pub pos: Pos,
}

impl Expr {
    /// Whether this is a name or a literal without parts, which refers to nothing else.
    pub(crate) fn is_name_or_literal(&self) -> bool {
        matches!(self, Self::Ident(..) | Self::Number(_) | Self::Str(..))
    }

    /// At least as many as [`Self::push_children`] appends, if it can be many.
    pub fn most_children(&self) -> usize {
        match self {
            Self::Array(items, _) | Self::Sequence(items) => items.len(),
            Self::Object(properties, _) => properties.len() * 2,
            Self::Class(class) => class.members.len() * 2,
            Self::SuperCall(call) => call.args.len(),
            Self::Template(template) => template.substitutions.len(),
            Self::TaggedTemplate(template) => template.substitutions.len() + 1,
            Self::Call(call) | Self::New(call) | Self::OptCall(call) => call.args.len() + 1,
            _ => 0,
        }
    }

    /// Appends the direct sub-expressions of `self`. Function bodies are not included:
    /// callers that need them walk the function separately, and function nesting is bounded
    /// by the parser.
    pub fn push_children<'a>(&'a self, out: &mut Vec<&'a Expr>) {
        match self {
            Self::Array(items, _) | Self::Sequence(items) => out.extend(items.iter()),
            Self::RegExp(_) | Self::BigInt(_) => {}
            Self::Object(properties, _) => {
                for (key, value) in properties {
                    if let PropKey::Computed(key) = key {
                        out.push(key);
                    }
                    out.push(value);
                }
            }
            Self::Class(class) => {
                out.extend(&class.decorators);
                out.extend(class.heritage.as_deref());
                for member in &class.members {
                    out.extend(&member.decorators);
                    if let PropKey::Computed(key) = &member.key {
                        out.push(key);
                    }
                    out.push(&member.value);
                }
            }
            Self::Unary(_, operand) => out.push(operand),
            Self::Yield(argument) => out.extend(argument.as_deref()),
            Self::Sloppy(literal) => out.push(literal),
            Self::YieldStar(operand) => out.push(operand),
            Self::PrivateMember(member) | Self::OptPrivateMember(member) => out.push(&member.0),
            Self::PrivateName(_) | Self::InitFields | Self::InitPrivate(_) | Self::Intrinsic(_) => {
            }
            Self::InitField(field) => out.push(&field.1),
            Self::InvokeStatic(callee) => out.push(callee),
            Self::DestructuringAssign { pattern, value } => {
                pattern.expressions(out);
                out.push(value);
            }
            Self::Await(operand) => out.push(operand),
            Self::Spread(operand) => out.push(operand),
            Self::SuperCall(call) => out.extend(call.args.iter()),
            Self::SuperMember(key, _) => out.push(key),
            Self::NewTarget(_) => {}
            Self::Template(template) => out.extend(template.substitutions.iter()),
            Self::TaggedTemplate(template) => {
                out.push(&template.tag);
                out.extend(template.substitutions.iter());
            }
            Self::TemplateObject(_) => {}
            Self::Accessor { .. } => {}
            Self::Update { target, .. } => out.push(target),
            Self::Binary(_, left, right) | Self::Logical(_, left, right) => {
                out.push(left);
                out.push(right);
            }
            Self::Conditional(parts) => {
                let (test, consequent, alternate) = &**parts;
                out.push(test);
                out.push(consequent);
                out.push(alternate);
            }
            Self::Assign { target, value, .. } | Self::LogicalAssign { target, value, .. } => {
                out.push(target);
                out.push(value);
            }
            Self::Member(member) => out.push(&member.0),
            Self::Index(object, key) => {
                out.push(object);
                out.push(key);
            }
            Self::Call(call) | Self::New(call) | Self::OptCall(call) => {
                out.push(&call.callee);
                out.extend(call.args.iter());
            }
            Self::OptMember(member) => out.push(&member.0),
            Self::Chain(object) => out.push(object),
            Self::OptIndex(object, key) => {
                out.push(object);
                out.push(key);
            }
            Self::Number(_)
            | Self::Str(..)
            | Self::Bool(_)
            | Self::Null(_)
            | Self::This(_)
            | Self::Ident(..)
            | Self::Hole
            | Self::Function(_) => {}
        }
    }

    fn is_leaf(&self) -> bool {
        matches!(
            self,
            Self::Number(_)
                | Self::Str(..)
                | Self::Bool(_)
                | Self::Null(_)
                | Self::This(_)
                | Self::Ident(..)
                | Self::Function(_)
        )
    }

    /// Moves every compound direct sub-expression into `out`, leaving `Null` in its place.
    fn take_children(&mut self, out: &mut Pending) {
        let mut take = |expr: &mut Expr| {
            if !expr.is_leaf() {
                out.push(core::mem::replace(expr, Expr::Bool(false)));
            }
        };
        match self {
            Self::Await(operand) => take(operand),
            Self::Spread(operand) => take(operand),
            Self::SuperCall(call) => call.args.iter_mut().for_each(take),
            Self::SuperMember(key, _) => take(key),
            Self::NewTarget(_) => {}
            Self::Template(template) => template.substitutions.iter_mut().for_each(take),
            Self::TaggedTemplate(template) => {
                take(&mut template.tag);
                template.substitutions.iter_mut().for_each(take);
            }
            Self::TemplateObject(_) => {}
            Self::Accessor { .. } => {}
            Self::Yield(argument) => {
                if let Some(argument) = argument {
                    take(argument);
                }
            }
            Self::YieldStar(operand) => take(operand),
            Self::PrivateMember(member) | Self::OptPrivateMember(member) => take(&mut member.0),
            Self::PrivateName(_) | Self::InitFields | Self::InitPrivate(_) | Self::Intrinsic(_) => {
            }
            Self::InitField(field) => take(&mut field.1),
            Self::InvokeStatic(callee) => take(callee),
            Self::DestructuringAssign { value, .. } => take(value),
            Self::Sloppy(literal) => take(literal),
            Self::Array(items, _) | Self::Sequence(items) => {
                if items.iter().any(|item| !item.is_leaf()) {
                    out.lists
                        .push(List::Items(core::mem::take(items).into_iter()));
                }
            }
            Self::RegExp(_) | Self::BigInt(_) => {}
            Self::Object(properties, _) => {
                let is_leaf = |(key, value): &(PropKey, Expr)| {
                    value.is_leaf() && !matches!(key, PropKey::Computed(_))
                };
                if !properties.iter().all(is_leaf) {
                    out.lists
                        .push(List::Properties(core::mem::take(properties).into_iter()));
                }
            }
            Self::Class(class) => {
                for decorator in class.decorators.iter_mut() {
                    take(decorator);
                }
                if let Some(heritage) = &mut class.heritage {
                    take(heritage);
                }
                for member in class.members.iter_mut() {
                    for decorator in member.decorators.iter_mut() {
                        take(decorator);
                    }
                    if let PropKey::Computed(key) = &mut member.key {
                        take(key);
                    }
                    take(&mut member.value);
                }
            }
            Self::Unary(_, operand) => take(operand),
            Self::Update { target, .. } => take(target),
            Self::Binary(_, left, right) | Self::Logical(_, left, right) => {
                take(left);
                take(right);
            }
            Self::Conditional(parts) => {
                let (test, consequent, alternate) = &mut **parts;
                take(test);
                take(consequent);
                take(alternate);
            }
            Self::Assign { target, value, .. } | Self::LogicalAssign { target, value, .. } => {
                take(target);
                take(value);
            }
            Self::Member(member) => take(&mut member.0),
            Self::Index(object, key) => {
                take(object);
                take(key);
            }
            Self::Call(call) | Self::New(call) | Self::OptCall(call) => {
                take(&mut call.callee);
                call.args.iter_mut().for_each(take);
            }
            Self::OptMember(member) => take(&mut member.0),
            Self::Chain(object) => take(object),
            Self::OptIndex(object, key) => {
                take(object);
                take(key);
            }
            Self::Number(_)
            | Self::Str(..)
            | Self::Bool(_)
            | Self::Null(_)
            | Self::This(_)
            | Self::Ident(..)
            | Self::Hole
            | Self::Function(_) => {}
        }
    }
}

/// Expressions to drop. The first has a place of its own, because most nodes have at most one
/// compound child, which then needs no list.
#[derive(Default)]
struct Pending {
    next: Option<Expr>,
    rest: Vec<Expr>,
    /// The elements of literals, which can be as many as the source has room for. They stay where
    /// they are until their turn comes, so that nothing has to be allocated for them.
    lists: Vec<List>,
}

enum List {
    Items(std::vec::IntoIter<Expr>),
    Properties(std::vec::IntoIter<(PropKey, Expr)>),
}

impl Pending {
    fn push(&mut self, expr: Expr) {
        if self.next.is_none() {
            self.next = Some(expr);
        } else {
            self.rest.push(expr);
        }
    }

    fn pop(&mut self) -> Option<Expr> {
        if let Some(next) = self.next.take().or_else(|| self.rest.pop()) {
            return Some(next);
        }
        while let Some(list) = self.lists.last_mut() {
            match list {
                List::Items(items) => {
                    if let Some(item) = items.find(|item| !item.is_leaf()) {
                        return Some(item);
                    }
                }
                List::Properties(properties) => {
                    for (key, value) in properties.by_ref() {
                        if let PropKey::Computed(key) = key {
                            self.next = Some(key);
                            self.rest.push(value);
                            return self.next.take();
                        }
                        if !value.is_leaf() {
                            return Some(value);
                        }
                    }
                }
            }
            self.lists.pop();
        }
        None
    }
}

/// The parser builds left-associative chains such as `1+1+…+1` iteratively, so expression
/// depth is bounded only by source size. The derived recursive drop would then overflow the
/// native stack; this drop uses an explicit worklist instead.
impl Drop for Expr {
    fn drop(&mut self) {
        if self.is_leaf() {
            return;
        }
        let mut pending = Pending::default();
        self.take_children(&mut pending);
        while let Some(mut expr) = pending.pop() {
            expr.take_children(&mut pending);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclKind {
    Var,
    Let,
    Const,
}

/// Whether a `const`-like declaration is `using` or `await using`, whose values are disposed
/// when the enclosing block, function body or loop completes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dispose {
    #[default]
    None,
    Sync,
    Async,
}

#[derive(Debug)]
pub struct Declarator {
    pub target: Binding,
    pub init: Option<Expr>,
    pub pos: Pos,
    /// The source offset at which the declaration has been initialized: a read of its names at
    /// or past it in the same function cannot be in the temporal dead zone.
    pub end: u32,
    /// `using` or `await using`, which the parser represents as `const`.
    pub dispose: Dispose,
}

/// What a declaration binds: a single name, or the names inside a destructuring pattern.
#[derive(Debug)]
pub enum Binding {
    Name(Name),
    Pattern(Pattern),
}

/// A destructuring pattern. A default applies when the value it receives is undefined.
#[derive(Debug)]
pub enum Pattern {
    /// A binding name and its position.
    Name(Name, Pos),
    /// `target = default`.
    Default(Box<Pattern>, Box<Expr>),
    /// `[a, , b, ...rest]`, where `None` is a hole.
    Array(Vec<Option<Pattern>>, Option<Box<Pattern>>),
    /// `{key: target, [computed]: target, ...rest}`.
    Object(Vec<(PropKey, Pattern)>, Option<Box<Pattern>>),
    /// A member or index expression, which an assignment pattern assigns in place.
    Target(Box<Expr>),
}

impl Pattern {
    /// The names this pattern binds, with their positions, in source order.
    pub fn bound_names(&self, out: &mut Vec<(Name, Pos)>) {
        match self {
            Pattern::Name(name, pos) => out.push((Name::clone(name), *pos)),
            Pattern::Target(_) => {}
            Pattern::Default(target, _) => target.bound_names(out),
            Pattern::Array(elements, rest) => {
                for element in elements.iter().flatten() {
                    element.bound_names(out);
                }
                if let Some(rest) = rest {
                    rest.bound_names(out);
                }
            }
            Pattern::Object(properties, rest) => {
                for (_, target) in properties {
                    target.bound_names(out);
                }
                if let Some(rest) = rest {
                    rest.bound_names(out);
                }
            }
        }
    }

    /// The expressions inside the pattern: defaults and computed keys.
    pub fn expressions<'a>(&'a self, out: &mut Vec<&'a Expr>) {
        match self {
            Pattern::Name(..) => {}
            Pattern::Target(target) => out.push(target),
            Pattern::Default(target, value) => {
                target.expressions(out);
                out.push(value);
            }
            Pattern::Array(elements, rest) => {
                for element in elements.iter().flatten() {
                    element.expressions(out);
                }
                if let Some(rest) = rest {
                    rest.expressions(out);
                }
            }
            Pattern::Object(properties, rest) => {
                for (key, target) in properties {
                    if let PropKey::Computed(key) = key {
                        out.push(key);
                    }
                    target.expressions(out);
                }
                if let Some(rest) = rest {
                    rest.expressions(out);
                }
            }
        }
    }
}

impl Declarator {
    /// Appends the names this declarator binds.
    pub fn names(&self, out: &mut Vec<Name>) {
        match &self.target {
            Binding::Name(name) => out.push(Name::clone(name)),
            Binding::Pattern(pattern) => {
                let mut names = Vec::new();
                pattern.bound_names(&mut names);
                out.extend(names.into_iter().map(|(name, _)| name));
            }
        }
    }

    /// The names this declarator binds, with their positions.
    pub fn bound_names(&self, out: &mut Vec<(Name, Pos)>) {
        match &self.target {
            Binding::Name(name) => out.push((Name::clone(name), self.pos)),
            Binding::Pattern(pattern) => pattern.bound_names(out),
        }
    }
}

#[derive(Debug)]
pub enum ForInit {
    Decl(DeclKind, Vec<Declarator>),
    Expr(Expr),
}

#[derive(Debug)]
pub enum Stmt {
    Decl(DeclKind, Vec<Declarator>),
    Expr(Expr),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    /// `with (object) body`, which sloppy code may use.
    With(Box<Expr>, Box<Stmt>, Pos),
    For(Box<ForStmt>),
    ForIn(Box<ForInStmt>),
    Return(Option<Expr>),
    Break(Option<Name>, Pos),
    Continue(Option<Name>, Pos),
    Throw(Expr),
    Try(Box<TryStmt>),
    Switch(Box<SwitchStmt>),
    Function(Rc<FunctionNode>),
    Labeled(Name, Box<Stmt>),
    Empty,
}

/// What each key of a `for`-`in` loop is stored into.
#[derive(Debug)]
pub enum ForInTarget {
    /// A `var`, `let` or `const` binding, which is initialized with each key.
    Decl(DeclKind, Name, Pos),
    /// An identifier or a member expression, assigned with each key.
    Target(Expr),
    /// A destructuring pattern, bound from each key or value.
    Pattern(DeclKind, Pattern),
    /// A destructuring assignment pattern, such as `[a, b]` in `for ([a, b] of list)`, assigned
    /// with each key or value.
    Destructure(Pattern),
}

/// The rare large statements are boxed so they do not widen every `Stmt`.
#[derive(Debug)]
pub struct ForInStmt {
    pub target: ForInTarget,
    pub object: Expr,
    pub body: Stmt,
    /// `for (target of object)`, which iterates the object's values instead of its keys.
    pub of: bool,
    /// `for await (target of object)`, which awaits the result of each step.
    pub is_await: bool,
    /// `for (using x of …)` or `for (await using x of …)`: each value is disposed after its
    /// iteration.
    pub dispose: Dispose,
    /// The assignment of a sloppy `for (var x = init in …)`, evaluated once before the object
    /// (Annex B.3.5).
    pub init: Option<Expr>,
}

/// The rare large statements are boxed so they do not widen every `Stmt`.
#[derive(Debug)]
pub struct ForStmt {
    pub init: Option<ForInit>,
    pub test: Option<Expr>,
    pub update: Option<Expr>,
    pub body: Stmt,
}

/// The case clauses share one lexical scope, so every body is kept together here.
#[derive(Debug)]
pub struct SwitchStmt {
    pub discriminant: Expr,
    pub cases: Vec<SwitchCase>,
}

#[derive(Debug)]
pub struct SwitchCase {
    /// `None` for the `default` clause.
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Debug)]
pub struct TryStmt {
    pub block: Vec<Stmt>,
    pub param: Option<Pattern>,
    /// The `catch` block, absent when the statement has only a `finally` block.
    pub handler: Option<Vec<Stmt>>,
    pub finalizer: Option<Vec<Stmt>>,
}

#[derive(Debug)]
pub struct FunctionNode {
    /// The function's source text, for `Function.prototype.toString`: absent for a function the
    /// parser made up, such as a default constructor or a field initializer.
    pub source: Option<SourceSpan>,
    pub name: Option<Name>,
    pub params: Vec<(Name, Pos)>,
    /// The default value of each parameter, in the same order as `params`, or nothing if none has
    /// one.
    pub defaults: Vec<Option<Expr>>,
    /// The rest parameter, which collects the arguments after `params`.
    pub rest: Option<Box<(Name, Pos)>>,
    /// The compiler drops this once it has the code of the function, as the tree of a script would
    /// otherwise take up memory next to all of its code.
    pub body: RefCell<Vec<Stmt>>,
    pub is_arrow: bool,
    pub is_generator: bool,
    pub is_async: bool,
    /// A method, getter or setter. It is not a constructor, and it has no `prototype` unless it is
    /// a generator.
    pub is_method: bool,
    /// A named function expression binds its own name inside its body.
    pub self_binding: bool,
    /// A sloppy block-level function declaration that also gets a `var` binding in its function,
    /// which takes the block binding's value when the declaration is evaluated (Annex B.3.2).
    /// The compiler sets it while declaring the enclosing body's names.
    pub annex_b: Cell<bool>,
    pub pos: Pos,
}

/// The binding name of a default export whose declaration or expression has no name of its own
/// (ECMA-262 16.2.3.7). It is not an identifier, so no source name can clash.
pub const DEFAULT_EXPORT: &str = "*default*";

/// The hidden binding of a module's `import.meta` object. It is not an identifier, so no source
/// name can clash.
pub const IMPORT_META: &str = "%import.meta";

/// The callees of `import.source(...)` and `import.defer(...)` calls in the syntax tree.
pub const IMPORT_SOURCE: &str = "%import.source";
pub const IMPORT_DEFER: &str = "%import.defer";

/// A module specifier and its import attributes (ECMA-262 16.2.1.3 ModuleRequest Record).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModuleRequest {
    pub specifier: Rc<str>,
    /// The attributes of a `with { ... }` clause, in source order, with distinct keys.
    pub attributes: Vec<(Rc<str>, Rc<str>)>,
    /// The phase the module is imported at.
    pub phase: ImportPhase,
}

/// The phase of a module request (ECMA-262 ModuleRequest Record [[Phase]]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImportPhase {
    /// An ordinary import, which evaluates the requested module.
    Evaluation,
    /// `import defer`: evaluating the module evaluates only the requested module's
    /// asynchronous dependencies.
    Defer,
    /// `import source`: the requested module is linked but not evaluated, and provides its
    /// module source object.
    Source,
}

/// What an import declaration takes from a module (ECMA-262 16.2.1.6 ImportEntry Record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportName {
    /// The export of this name.
    Name(Name),
    /// `* as local`: the module namespace object.
    Namespace,
    /// `defer * as local`: a deferred module namespace object, which evaluates the module when a
    /// property is first read.
    DeferredNamespace,
    /// `source local`: the module's source object.
    Source,
}

#[derive(Clone, Debug)]
pub struct ImportEntry {
    /// The index of the request in `Module::requests`.
    pub request: u32,
    pub import_name: ImportName,
    pub local: Name,
    pub pos: Pos,
}

/// What an export entry re-exports from another module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportImportName {
    Name(Name),
    /// `export * as name from`: the module namespace object.
    All,
    /// `export * from`: every export but `default`.
    AllButDefault,
    /// The re-export of an `import source` binding: the module source object.
    Source,
}

/// An export entry (ECMA-262 16.2.3 ExportEntry Record).
#[derive(Clone, Debug)]
pub struct ExportEntry {
    /// `None` only for `export * from`.
    pub export_name: Option<Name>,
    /// The index of the request in `Module::requests`, for a re-export.
    pub request: Option<u32>,
    pub import_name: Option<ExportImportName>,
    /// The local binding, for a local export.
    pub local: Option<Name>,
    pub pos: Pos,
}

/// A parsed Module (ECMA-262 16.2.1.6 ParseModule): its statements, with import declarations
/// removed and export declarations replaced by what they declare, and its entries.
#[derive(Debug, Default)]
pub struct Module {
    pub body: Vec<Stmt>,
    /// The requested modules, in source order, without duplicates.
    pub requests: Vec<ModuleRequest>,
    pub imports: Vec<ImportEntry>,
    pub local_exports: Vec<ExportEntry>,
    pub indirect_exports: Vec<ExportEntry>,
    pub star_exports: Vec<ExportEntry>,
    /// Whether the module body awaits at its top level, which makes it an async module.
    pub has_await: bool,
}
