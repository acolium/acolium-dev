//! Syntax tree for the supported subset. It lives only while one script is compiled.

use std::rc::Rc;

pub type Name = Rc<str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub line: u32,
    pub column: u32,
    /// Byte offset, used to decide whether a reference follows its lexical declaration.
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
}

#[derive(Debug)]
pub enum PropKey {
    Named(Name),
    Computed(Expr),
}

#[derive(Debug)]
pub enum Expr {
    Number(f64),
    Str(Rc<[u16]>),
    Bool(bool),
    Null,
    This(Pos),
    Ident(Name, Pos),
    Array(Vec<Expr>),
    Object(Vec<(PropKey, Expr)>),
    Function(Rc<FunctionNode>),
    Unary(UnaryOp, Box<Expr>),
    Update {
        increment: bool,
        prefix: bool,
        target: Box<Expr>,
    },
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Logical(LogicOp, Box<Expr>, Box<Expr>),
    Conditional(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign {
        op: Option<BinOp>,
        target: Box<Expr>,
        value: Box<Expr>,
    },
    Sequence(Vec<Expr>),
    Member(Box<Expr>, Name),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>, Pos),
    New(Box<Expr>, Vec<Expr>, Pos),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclKind {
    Var,
    Let,
    Const,
}

#[derive(Debug)]
pub struct Declarator {
    pub name: Name,
    pub init: Option<Expr>,
    pub pos: Pos,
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
    For {
        init: Option<ForInit>,
        test: Option<Expr>,
        update: Option<Expr>,
        body: Box<Stmt>,
    },
    Return(Option<Expr>),
    Break(Option<Name>, Pos),
    Continue(Option<Name>, Pos),
    Throw(Expr),
    Try {
        block: Vec<Stmt>,
        param: Option<(Name, Pos)>,
        handler: Vec<Stmt>,
    },
    Function(Rc<FunctionNode>),
    Labeled(Name, Box<Stmt>),
    Empty,
}

#[derive(Debug)]
pub struct FunctionNode {
    pub name: Option<Name>,
    pub params: Vec<(Name, Pos)>,
    pub body: Vec<Stmt>,
    pub is_arrow: bool,
    /// A named function expression binds its own name inside its body.
    pub self_binding: bool,
    pub pos: Pos,
}
