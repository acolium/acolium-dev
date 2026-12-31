//! Recursive-descent parser with an explicit nesting budget.
//!
//! Every recursive production charges one unit of `depth`, so hostile nesting produces a
//! deterministic `SyntaxError` instead of exhausting the native stack.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use crate::ast::{
    BinOp, Binding, CallExpr, ClassMember, ClassMemberKind, ClassNode, DeclKind, Declarator,
    Dispose, EvalContext, Expr, FieldKey, ForInStmt, ForInTarget, ForInit, ForStmt, FunctionNode,
    Intrinsic, LogicOp, ModuleRequest, Name, Pattern, Pos, PrivateElementKind, PropKey,
    RegExpLiteral, SourceSpan, Stmt, SuperCall, SwitchCase, SwitchStmt, TaggedTemplate,
    TemplateLiteral, TryStmt, UnaryOp, computed_field_name, private_element_name,
};
use crate::error::{SourceError, SourceErrorKind};
use crate::lexer::{Kw, Lexer, P, TemplateChunk, Tok, Token};
use crate::string::number_to_string;

mod module;

/// Bounds recursion by native stack bytes as well as by nesting count, because frame sizes
/// differ widely between build profiles. Only addresses are compared; nothing is dereferenced.
#[derive(Clone, Copy, Debug)]
pub struct StackGuard {
    base: usize,
    bytes: usize,
}

impl StackGuard {
    /// Allows `bytes` of stack below the address `base`.
    #[must_use]
    pub fn new(base: usize, bytes: usize) -> Self {
        Self { base, bytes }
    }

    /// Allows `bytes` of stack from here on.
    #[inline(never)]
    #[must_use]
    pub fn here(bytes: usize) -> Self {
        let marker = 0_u8;
        Self::new(core::ptr::from_ref(&marker) as usize, bytes)
    }

    #[inline(never)]
    #[must_use]
    pub fn exhausted(self) -> bool {
        let marker = 0_u8;
        let here = core::ptr::from_ref(&marker) as usize;
        self.base.saturating_sub(here) > self.bytes
    }
}

pub const MAX_NESTING_DEPTH: u32 = 256;
/// The message of an error about source text that is nested too deeply.
pub const NESTING_TOO_DEEP: &str = "nesting too deep";

const EOF_TOKEN: Token = Token {
    tok: Tok::Eof,
    newline_before: false,
    start: 0,
    end: 0,
    legacy: false,
    escaped: false,
};

/// Tokens read but not yet consumed. The current token and the one after it, which is all that
/// most of the grammar looks at, have places of their own.
struct Ahead {
    /// `Eof` when there are no tokens.
    current: Token,
    /// `Eof` when there are fewer than two tokens.
    next: Token,
    /// The tokens after those two.
    later: VecDeque<Token>,
    len: usize,
}

impl Ahead {
    const fn new() -> Self {
        Self {
            current: EOF_TOKEN,
            next: EOF_TOKEN,
            later: VecDeque::new(),
            len: 0,
        }
    }

    fn get(&self, offset: usize) -> Option<&Token> {
        match offset {
            _ if offset >= self.len => None,
            0 => Some(&self.current),
            1 => Some(&self.next),
            _ => self.later.get(offset - 2),
        }
    }

    fn push(&mut self, token: Token) {
        match self.len {
            0 => self.current = token,
            1 => self.next = token,
            _ => self.later.push_back(token),
        }
        self.len += 1;
    }

    /// Whether there is memory for one more token.
    fn can_grow(&mut self) -> bool {
        self.later.len() < self.later.capacity() || self.later.try_reserve(1).is_ok()
    }

    /// Ends the stream with `eof`, in place of the last of at least two tokens.
    fn end_with(&mut self, eof: Token) {
        *self.later.back_mut().unwrap_or(&mut self.next) = eof;
    }

    /// Takes the current token. There must be one after it.
    fn pop(&mut self) -> Token {
        self.len -= 1;
        let later = if self.len > 1 {
            self.later.pop_front()
        } else {
            None
        };
        let next = core::mem::replace(&mut self.next, later.unwrap_or(EOF_TOKEN));
        core::mem::replace(&mut self.current, next)
    }

    fn truncate(&mut self, len: usize) {
        if len < 1 {
            self.current = EOF_TOKEN;
        }
        if len < 2 {
            self.next = EOF_TOKEN;
        }
        self.later.truncate(len.saturating_sub(2));
        self.len = self.len.min(len);
    }

    fn clear(&mut self) {
        self.truncate(0);
    }
}

/// Recursive-descent parser over a token stream lexed on demand, so the tokens of the whole
/// source are never held at once.
pub struct Parser<'a> {
    lexer: Lexer<'a>,
    /// Tokens read but not yet consumed. Holds at least the
    /// current token and one lookahead until the stream ends, and ends in `Eof` once it has.
    ahead: Ahead,
    /// Whether the lexer has produced `Eof` or failed.
    exhausted: bool,
    /// The lexer's error, reported in place of any parse error, exactly as when the whole
    /// source was lexed before parsing.
    lex_error: Option<SourceError>,
    depth: u32,
    stack: StackGuard,
    in_function: bool,
    /// Whether `yield` begins a yield expression: true only in a generator body.
    in_generator: bool,
    /// Whether `await` begins an await expression: true only in an async body.
    in_async: bool,
    /// How many function bodies enclose the parser, which `arguments_forbidden` is measured against.
    function_depth: usize,
    /// The function depth at which `arguments` is an early error: inside a class field initializer
    /// or a static block, where no function of its own has been entered.
    arguments_forbidden: Option<usize>,
    /// The function depth at which `await` is a reserved identifier: a class static block and
    /// the arrows inside it, but not ordinary functions nested in it (ECMA-262 15.7.1).
    await_reserved: Option<usize>,
    /// Set by a static block for the function body it is about to parse, whose own statements
    /// may not `return`. Arrow and function bodies nested in it reset the flag.
    static_block_pending: bool,
    /// The decorators of the class about to be parsed, which `class_tail` takes.
    pending_decorators: Vec<Expr>,
    /// Early errors of object literals that are valid only as assignment patterns: a
    /// CoverInitializedName and a repeated `__proto__` (ECMA-262 13.2.5.1). Converting a literal
    /// to a pattern drops those recorded while it was parsed; any left fail the script.
    cover_errors: Vec<SourceError>,
    /// The start offsets of array and object literals that cannot become assignment patterns:
    /// an element is a parenthesized literal or assignment, or such a literal (ECMA-262 13.15.1).
    unpatternable: Vec<u32>,
    /// The source offsets of the opening parenthesis of the last parenthesized expression and
    /// of the token after its closing one: an assignment target spanning exactly these is
    /// parenthesized, so it is not an identifier reference or a pattern (ECMA-262 13.15.1).
    last_parenthesized: (u32, u32),
    /// The start offset of the last consumed token, and the offset just past its end: the end of
    /// the source text of the construct that the token closed.
    prev_start: u32,
    prev_end: u32,
    /// Whether the statements being parsed are a class static block's own, where `return` is
    /// an early error.
    in_static_block: bool,
    /// The private names that each enclosing class body declares and references.
    private_scopes: Vec<PrivateScope>,
    /// The places of the requests of a module.
    requests: HashMap<ModuleRequest, u32>,
    /// Whether the code being parsed is strict: a `use strict` directive, or a class body.
    strict: bool,
    /// Whether the parenthesised parameters of an arrow are being parsed, where `yield` may not be
    /// an expression.
    arrow_params: bool,
    loop_depth: u32,
    switch_depth: u32,
    labels: Vec<Name>,
    /// The non-arrow function being parsed, which decides the `super` forms it may use.
    home: FnContext,
    /// Whether the statement list being parsed may hold `using` declarations: a block or
    /// function body may, but the top level of a script and a `case` clause may not.
    using_allowed: bool,
    /// Whether the source is a Module, where `await` is reserved everywhere.
    module: bool,
    /// Whether a Module's top level awaits.
    module_await: bool,
    /// Whether the declaration being parsed is `export default`'s, which may be anonymous.
    default_export: bool,
}

/// The function context that decides which `super` forms and `new.target` are allowed. Arrow
/// functions keep the context of the function they appear in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FnContext {
    /// Top-level code: `new.target` and `super` are early errors.
    TopLevel,
    /// An ordinary function: `new.target` is allowed, `super` is an early error.
    Ordinary,
    /// An object literal method. It needs a home object, which is not supported yet.
    ObjectMethod,
    /// A class method or base constructor: `super.name` is allowed.
    Method,
    /// A derived class constructor: `super(...)` is allowed as well.
    DerivedConstructor,
}

type PResult<T> = Result<T, SourceError>;

fn kw_text(keyword: Kw) -> &'static str {
    match keyword {
        Kw::Break => "break",
        Kw::Case => "case",
        Kw::Catch => "catch",
        Kw::Class => "class",
        Kw::Const => "const",
        Kw::Continue => "continue",
        Kw::Debugger => "debugger",
        Kw::Default => "default",
        Kw::Delete => "delete",
        Kw::Do => "do",
        Kw::Else => "else",
        Kw::Export => "export",
        Kw::Extends => "extends",
        Kw::False => "false",
        Kw::Finally => "finally",
        Kw::For => "for",
        Kw::Function => "function",
        Kw::If => "if",
        Kw::Import => "import",
        Kw::In => "in",
        Kw::Instanceof => "instanceof",
        Kw::Let => "let",
        Kw::New => "new",
        Kw::Null => "null",
        Kw::Return => "return",
        Kw::Super => "super",
        Kw::Switch => "switch",
        Kw::This => "this",
        Kw::Throw => "throw",
        Kw::True => "true",
        Kw::Try => "try",
        Kw::Typeof => "typeof",
        Kw::Var => "var",
        Kw::Void => "void",
        Kw::While => "while",
        Kw::With => "with",
        Kw::Yield => "yield",
    }
}

fn binary_precedence(tok: &Tok, allow_in: bool) -> Option<(u8, BinOp)> {
    let Tok::Punct(punct) = tok else {
        return match tok {
            Tok::Keyword(Kw::Instanceof) => Some((7, BinOp::InstanceOf)),
            Tok::Keyword(Kw::In) if allow_in => Some((7, BinOp::In)),
            _ => None,
        };
    };
    Some(match punct {
        P::Pipe => (3, BinOp::BitOr),
        P::Caret => (4, BinOp::BitXor),
        P::Amp => (5, BinOp::BitAnd),
        P::EqEq => (6, BinOp::Eq),
        P::NotEq => (6, BinOp::Ne),
        P::EqEqEq => (6, BinOp::StrictEq),
        P::NotEqEq => (6, BinOp::StrictNe),
        P::Lt => (7, BinOp::Lt),
        P::Gt => (7, BinOp::Gt),
        P::Le => (7, BinOp::Le),
        P::Ge => (7, BinOp::Ge),
        P::Shl => (8, BinOp::Shl),
        P::Shr => (8, BinOp::Shr),
        P::UShr => (8, BinOp::UShr),
        P::Plus => (9, BinOp::Add),
        P::Minus => (9, BinOp::Sub),
        P::Star => (10, BinOp::Mul),
        P::Slash => (10, BinOp::Div),
        P::Percent => (10, BinOp::Mod),
        P::StarStar => (11, BinOp::Exp),
        _ => return None,
    })
}

/// A parameter list: the names, the default of each name, and the rest parameter.
struct Params {
    names: Vec<(Name, Pos)>,
    defaults: Vec<Option<Expr>>,
    rest: Option<(Name, Pos)>,
    /// Destructuring parameters: the pattern, and the hidden name that receives the argument.
    patterns: Vec<(Pattern, Name, Pos)>,
}

impl Params {
    fn add(&mut self, name: (Name, Pos), default: Option<Expr>) -> PResult<()> {
        // The list of defaults stays empty as long as there is none.
        if default.is_some() || !self.defaults.is_empty() {
            self.defaults.resize_with(self.names.len(), || None);
            push(&mut self.defaults, default)?;
        }
        add(&mut self.names, name)
    }
}

/// Adds `item` to a list of the tree. Most lists have one item, and a vector starts with room for
/// four.
fn add<T>(list: &mut Vec<T>, item: T) -> PResult<()> {
    if list.capacity() == 0 {
        list.reserve_exact(1);
    }
    push(list, item)
}

/// An empty list with room for `len` items.
fn list_of<T>(len: usize) -> PResult<Vec<T>> {
    let mut list = Vec::new();
    match list.try_reserve_exact(len) {
        Ok(()) => Ok(list),
        Err(_) => Err(SourceError::out_of_memory()),
    }
}

/// Adds `item` to a list that can be as long as the source.
#[inline]
fn push<T>(list: &mut Vec<T>, item: T) -> PResult<()> {
    if !crate::string::can_grow(list) {
        return Err(SourceError::out_of_memory());
    }
    list.push(item);
    Ok(())
}

/// A list of the tree without the room that it has left over from growing. Most lists are short,
/// and a vector starts with room for four.
fn exact<T>(mut list: Vec<T>) -> Vec<T> {
    list.shrink_to_fit();
    list
}

/// Binds each destructuring parameter from its hidden name, before the body runs.
fn with_parameter_bindings(patterns: Vec<(Pattern, Name, Pos)>, body: Vec<Stmt>) -> Vec<Stmt> {
    if patterns.is_empty() {
        return body;
    }
    let mut statements: Vec<Stmt> = patterns
        .into_iter()
        .map(|(pattern, name, pos)| {
            Stmt::Decl(
                DeclKind::Let,
                vec![Declarator {
                    target: Binding::Pattern(pattern),
                    init: Some(Expr::Ident(name, pos)),
                    pos,
                    // Defaults inside the pattern can read its names before they are bound.
                    end: u32::MAX,
                    dispose: Dispose::None,
                }],
            )
        })
        .collect();
    statements.extend(body);
    exact(statements)
}

/// A literal, marked as a legacy form when its token spelled one.
fn sloppy_if(legacy: bool, literal: Expr) -> Expr {
    if legacy {
        Expr::Sloppy(Box::new(literal))
    } else {
        literal
    }
}

/// Moves the expression out of `expr`, leaving `Null` behind.
fn take_expr(expr: &mut Expr) -> Expr {
    core::mem::replace(expr, Expr::Bool(false))
}

fn assignment_operator(punct: P) -> Option<Option<BinOp>> {
    Some(match punct {
        P::Assign => None,
        P::PlusAssign => Some(BinOp::Add),
        P::MinusAssign => Some(BinOp::Sub),
        P::StarAssign => Some(BinOp::Mul),
        P::SlashAssign => Some(BinOp::Div),
        P::PercentAssign => Some(BinOp::Mod),
        P::StarStarAssign => Some(BinOp::Exp),
        P::ShlAssign => Some(BinOp::Shl),
        P::ShrAssign => Some(BinOp::Shr),
        P::UShrAssign => Some(BinOp::UShr),
        P::AmpAssign => Some(BinOp::BitAnd),
        P::PipeAssign => Some(BinOp::BitOr),
        P::CaretAssign => Some(BinOp::BitXor),
        _ => return None,
    })
}

/// The private names of one class body: the ones it declares, and the references to names it does
/// not declare, which an enclosing class may still declare.
#[derive(Default)]
struct PrivateScope {
    declared: Vec<Name>,
    referenced: Vec<(Name, Pos)>,
}

/// The value of an assignment to a parenthesized target, which is not an identifier reference
/// and so does not name an anonymous function (ECMA-262 13.15.2 step 1.c). A one-element
/// sequence evaluates the same and is not a function definition.
fn unnamed_if(parenthesized: bool, value: Expr) -> Expr {
    if parenthesized {
        Expr::Sequence(Box::new([value]))
    } else {
        value
    }
}

/// Whether `expr` is a private member reference, which `delete` may not take (ECMA-262 13.5.1.1).
fn is_private_reference(expr: &Expr) -> bool {
    match expr {
        Expr::PrivateMember(..) | Expr::OptPrivateMember(..) => true,
        Expr::Chain(inner) => is_private_reference(inner),
        _ => false,
    }
}

fn is_assignment_target(expr: &Expr) -> bool {
    if let Expr::Ident(name, _) = expr {
        // `import.meta` is not a valid assignment target.
        return &**name != crate::ast::IMPORT_META;
    }
    matches!(
        expr,
        Expr::Member(..) | Expr::Index(..) | Expr::PrivateMember(..) | Expr::SuperMember(..)
    )
}

/// What an open bracket belongs to, in text that is read before it is parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// Parentheses or square brackets of an expression, or of parameters.
    Group,
    /// The head of an `if`, a loop or the like, which a statement follows.
    ControlHead,
    /// A block or a function body. It ends a statement, or else an expression.
    Block {
        is_statement: bool,
    },
    Class {
        is_statement: bool,
    },
    /// An object literal or pattern.
    Object,
    /// A substitution of a template.
    Template,
}

/// A `function` or `class` whose body has not started.
#[derive(Clone, Copy, Debug)]
struct PendingBody {
    /// The number of brackets around it.
    depth: usize,
    is_class: bool,
    is_declaration: bool,
    function: FunctionKind,
}

/// Whether `await` and `yield` are operators in a function, and not names.
#[derive(Clone, Copy, Debug, Default)]
struct FunctionKind {
    is_async: bool,
    is_generator: bool,
}

/// An open bracket.
#[derive(Clone, Copy, Debug)]
struct Level {
    open: Open,
    /// The index of the bracket's token.
    start: usize,
    /// How many conditional expressions in it lack their colon.
    ternaries: usize,
    /// The function around the text in the bracket.
    function: FunctionKind,
    /// The function that the text is in now: also an arrow function whose body is an expression.
    current: FunctionKind,
    /// The `async` and `*` before a method in an object literal or a class.
    method: FunctionKind,
}

/// How far [`Parser::arrow_head_tokens`] has followed the text of a possible arrow head. A slash
/// starts a regular expression literal or divides, depending on what the brackets before it are.
struct HeadScan {
    levels: Vec<Level>,
    /// The function around the head, and the one that the text outside of brackets is in now.
    outer: FunctionKind,
    outer_current: FunctionKind,
    /// The index of the bracket that the bracket closed last had opened.
    closed_start: usize,
    bodies: Vec<PendingBody>,
    /// Whether an operand comes next, so that a slash starts a regular expression literal.
    before_operand: bool,
    /// Whether a statement starts next, so that a brace opens a block.
    statement_start: bool,
}

impl HeadScan {
    fn is_in(&self, open: Open) -> bool {
        self.levels.last().is_some_and(|level| level.open == open)
    }

    /// The function that the text is in now.
    fn function(&self) -> FunctionKind {
        self.levels
            .last()
            .map_or(self.outer_current, |level| level.current)
    }

    fn set_function(&mut self, function: FunctionKind) {
        match self.levels.last_mut() {
            Some(level) => level.current = function,
            None => self.outer_current = function,
        }
    }

    fn open(&mut self, open: Open, start: usize) {
        self.open_in(open, start, self.function());
    }

    fn open_in(&mut self, open: Open, start: usize, function: FunctionKind) {
        self.levels.push(Level {
            open,
            start,
            ternaries: 0,
            function,
            current: function,
            method: FunctionKind::default(),
        });
        self.before_operand = true;
        self.statement_start = matches!(open, Open::Block { .. });
    }

    /// Closes the innermost bracket. A statement or an operand has ended there.
    fn close(&mut self) {
        let closed = self.levels.pop().map(|level| {
            self.closed_start = level.start;
            level.open
        });
        if let (Some(Open::Block { .. }), Some(level)) = (closed, self.levels.last_mut()) {
            level.method = FunctionKind::default();
        }
        self.statement_start = matches!(
            closed,
            Some(
                Open::ControlHead
                    | Open::Block { is_statement: true }
                    | Open::Class { is_statement: true }
            )
        );
        self.before_operand = self.statement_start;
        while self
            .bodies
            .last()
            .is_some_and(|body| body.depth > self.levels.len())
        {
            self.bodies.pop();
        }
    }

    /// A comma or a semicolon ends what an arrow function returns, and the item it is in.
    fn end_item(&mut self) {
        match self.levels.last_mut() {
            Some(level) => {
                level.current = level.function;
                level.method = FunctionKind::default();
            }
            None => self.outer_current = self.outer,
        }
    }

    /// The function or class whose body may start inside `depth` brackets.
    fn take_body(&mut self, depth: usize) -> Option<PendingBody> {
        match self.bodies.last() {
            Some(body) if body.depth == depth => self.bodies.pop(),
            _ => None,
        }
    }
}

impl<'a> Parser<'a> {
    /// A target of `=`, a compound assignment, an update or a for-in/of head. Sloppy code also
    /// accepts a call, which throws a ReferenceError after the call when it is assigned (Annex B
    /// Runtime Errors for Function Call Assignment Targets). An ImportCall, whose callee is an
    /// internal `%` name, is not a CallExpression and stays an early error.
    fn is_simple_target(&self, expr: &Expr) -> bool {
        is_assignment_target(expr)
            || (!self.strict
                && matches!(expr, Expr::Call(call)
                    if !matches!(&call.callee, Expr::Ident(name, _) if name.starts_with('%'))))
    }

    pub fn new(source: &'a str) -> Self {
        Self::with_lone_surrogates(source, &[])
    }

    /// A parser over source text from a JavaScript string, whose lone surrogates `lone` lists
    /// (see `JsStr::to_source_text`).
    #[must_use]
    pub fn with_lone_surrogates(source: &'a str, lone: &'a [(u32, u16)]) -> Self {
        let mut parser = Self {
            lexer: Lexer::with_lone_surrogates(source, lone),
            ahead: Ahead::new(),
            exhausted: false,
            lex_error: None,
            depth: 0,
            stack: StackGuard::here(crate::Limits::default().native_stack_bytes),
            in_function: false,
            in_generator: false,
            in_async: false,
            function_depth: 0,
            arguments_forbidden: None,
            await_reserved: None,
            static_block_pending: false,
            pending_decorators: Vec::new(),
            cover_errors: Vec::new(),
            unpatternable: Vec::new(),
            last_parenthesized: (u32::MAX, u32::MAX),
            prev_start: 0,
            prev_end: 0,
            in_static_block: false,
            private_scopes: Vec::new(),
            requests: HashMap::new(),
            strict: false,
            arrow_params: false,
            loop_depth: 0,
            switch_depth: 0,
            labels: Vec::new(),
            home: FnContext::TopLevel,
            using_allowed: false,
            module: false,
            module_await: false,
            default_export: false,
        };
        parser.fill(1);
        parser
    }

    /// Limits the native stack of the parser, which is otherwise the default of `Limits`.
    #[must_use]
    pub fn with_stack(mut self, stack: StackGuard) -> Self {
        self.stack = stack;
        self
    }

    pub fn parse_script(self) -> PResult<Vec<Stmt>> {
        self.parse_script_in(false)
    }

    /// Parses a script, as strict code from the start when `strict`: the code of a direct eval
    /// whose caller is strict (ECMA-262 19.2.1.1 PerformEval step 10).
    pub fn parse_script_in(self, strict: bool) -> PResult<Vec<Stmt>> {
        self.parse_eval(strict, EvalContext::default(), None)
    }

    /// Parses the code of a direct eval, which may use what `context` allows and, when
    /// `private_names` is given, the private names of the class bodies around the call.
    pub fn parse_eval(
        self,
        strict: bool,
        context: EvalContext,
        private_names: Option<Vec<Name>>,
    ) -> PResult<Vec<Stmt>> {
        let text = self.lexer.text();
        self.parse_code(strict, context, private_names)
            .map_err(|error| error.placed(text))
    }

    fn parse_code(
        mut self,
        strict: bool,
        context: EvalContext,
        private_names: Option<Vec<Name>>,
    ) -> PResult<Vec<Stmt>> {
        self.strict = strict || self.starts_with_use_strict(0);
        self.home = if context.super_call {
            FnContext::DerivedConstructor
        } else if context.super_property {
            FnContext::Method
        } else if context.new_target {
            FnContext::Ordinary
        } else {
            FnContext::TopLevel
        };
        if context.no_arguments {
            self.arguments_forbidden = Some(0);
        }
        let private = private_names.is_some();
        if let Some(declared) = private_names {
            self.private_scopes.push(PrivateScope {
                declared,
                referenced: Vec::new(),
            });
        }
        let mut body = Vec::new();
        let mut result = Ok(());
        while !self.at(&Tok::Eof) {
            match self.statement() {
                Ok(statement) => push(&mut body, statement)?,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        if let Err(error) = result {
            // A lexer error later in the source takes precedence over this parse error.
            while !self.exhausted {
                self.ahead.clear();
                self.fill(0);
            }
            return Err(self.lex_error.take().unwrap_or(error));
        }
        if let Some(error) = self.lex_error.take() {
            return Err(error);
        }
        if let Some(error) = self.cover_errors.first() {
            return Err(error.clone());
        }
        if private {
            self.close_private_scope()?;
        }
        Ok(body)
    }

    /// Lexes until the token at `offset` past the current one is buffered or the stream ends.
    /// A lexer error ends the stream with `Eof` and is recorded for `parse_script`.
    fn fill(&mut self, offset: usize) {
        let eof = |start| Token {
            tok: Tok::Eof,
            newline_before: false,
            start,
            end: 0,
            legacy: false,
            escaped: false,
        };
        while self.ahead.len <= offset && !self.exhausted {
            if self.ahead.len > 1 && !self.ahead.can_grow() {
                self.lex_error = Some(SourceError::out_of_memory());
                self.exhausted = true;
                self.ahead.end_with(eof(0));
                return;
            }
            let token = match self.lexer.next_token() {
                Ok(token) => token,
                Err(error) => {
                    let start = error.column;
                    self.lex_error = Some(error);
                    eof(start)
                }
            };
            self.exhausted = matches!(token.tok, Tok::Eof);
            self.ahead.push(token);
        }
    }

    fn current(&self) -> &Token {
        &self.ahead.current
    }

    /// The token `offset` past the current one, or `Eof` past the end. Offsets 0 and 1 are
    /// always buffered; farther lookahead must call `fill` first.
    fn peek_tok(&self, offset: usize) -> &Tok {
        // Past its end the stream stays at its last token, which is `Eof`.
        self.ahead.get(offset).map_or(&Tok::Eof, |token| &token.tok)
    }

    fn pos(&self) -> Pos {
        let token = self.current();
        Pos {
            offset: token.start,
        }
    }

    fn at(&self, tok: &Tok) -> bool {
        &self.current().tok == tok
    }

    fn at_punct(&self, punct: P) -> bool {
        matches!(self.current().tok, Tok::Punct(found) if found == punct)
    }

    fn at_kw(&self, keyword: Kw) -> bool {
        matches!(self.current().tok, Tok::Keyword(found) if found == keyword)
    }

    /// Whether the current token is the contextual word `word` spelled without escapes. An
    /// escaped spelling is an ordinary identifier and never acts as the keyword.
    /// Whether a sloppy-mode `let` at the current token starts a lexical declaration: a
    /// binding identifier or pattern follows it. Otherwise `let` is an identifier.
    fn let_starts_declaration(&mut self) -> bool {
        if !self.at_kw(Kw::Let) {
            return false;
        }
        if self.strict {
            return true;
        }
        self.fill(1);
        matches!(
            self.peek_tok(1),
            Tok::Ident(_)
                | Tok::EscapedWord(_)
                | Tok::Keyword(Kw::Yield | Kw::Let)
                | Tok::Punct(P::LBracket | P::LBrace)
        )
    }

    /// In a Statement position, sloppy `let` followed by a line break (and not by `[`) is an
    /// identifier expression statement; ASI then ends it (ECMA-262 14.5, 14.7).
    fn let_identifier_statement(&mut self) -> PResult<Option<Stmt>> {
        if self.strict || !self.at_kw(Kw::Let) {
            return Ok(None);
        }
        self.fill(1);
        if *self.peek_tok(1) == Tok::Punct(P::Colon) {
            // `let:` is a label; the labelled statement keeps the Statement-position rules.
            self.reject_declaration_in_statement_position()?;
            return self.statement().map(Some);
        }
        let next_is_bracket = matches!(self.peek_tok(1), Tok::Punct(P::LBracket));
        if next_is_bracket || (self.let_starts_declaration() && !self.newline_before_peek(1)) {
            return Ok(None);
        }
        let expr = self.expression(true)?;
        self.consume_semicolon()?;
        Ok(Some(Stmt::Expr(expr)))
    }

    /// Whether a line terminator precedes the token `offset` places ahead. `async` must be
    /// followed on the same line to start an async method.
    fn newline_before_peek(&mut self, offset: usize) -> bool {
        self.fill(offset);
        self.ahead
            .get(offset)
            .is_some_and(|token| token.newline_before)
    }

    fn at_word(&self, word: &str) -> bool {
        let token = self.current();
        !token.escaped && matches!(&token.tok, Tok::Ident(name) if &**name == word)
    }

    /// Whether `await` may not be an identifier here: in async code, and in a class static
    /// block outside any nested ordinary function.
    fn await_reserved_here(&self) -> bool {
        self.module || self.in_async || self.await_reserved == Some(self.function_depth)
    }

    /// Whether the keyword `keyword` may stand as an IdentifierReference here: `yield`
    /// outside strict code and generators, and `let` outside strict code.
    fn keyword_is_identifier(&self, keyword: Kw) -> bool {
        match keyword {
            Kw::Yield => !self.strict && !self.in_generator,
            Kw::Let => !self.strict,
            _ => false,
        }
    }

    /// Whether the current token may be an IdentifierReference, as an object shorthand
    /// property needs: a plain identifier, an allowed keyword, or an allowed escaped word.
    fn at_identifier_reference(&self) -> bool {
        match &self.current().tok {
            Tok::Ident(_) => true,
            Tok::Keyword(keyword) => self.keyword_is_identifier(*keyword),
            Tok::EscapedWord(_) => self.escaped_identifier().is_some(),
            _ => false,
        }
    }

    /// The name of an escaped reserved word that may stand as an identifier here. Only words
    /// that are not reserved in the current context qualify: `yield` outside strict code and
    /// generators, and `let` outside strict code.
    fn escaped_identifier(&self) -> Option<Name> {
        let Tok::EscapedWord(name) = &self.current().tok else {
            return None;
        };
        let allowed = match &**name {
            "yield" => !self.strict && !self.in_generator,
            "let" => !self.strict,
            _ => false,
        };
        allowed.then(|| Rc::clone(name))
    }

    fn advance(&mut self) -> Token {
        // The final `Eof` stays current, as the parser may test for it repeatedly.
        if self.ahead.len < 2 {
            return self.ahead.current.clone();
        }
        let token = self.ahead.pop();
        self.fill(1);
        if !matches!(token.tok, Tok::Eof) {
            self.prev_start = token.start;
            self.prev_end = token.end;
        }
        token
    }

    fn eat_punct(&mut self, punct: P) -> bool {
        if self.at_punct(punct) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error_at(&self, kind: SourceErrorKind, message: &'static str) -> SourceError {
        SourceError::at(kind, message, self.current().start)
    }

    /// Reads a regular expression literal. The lexer read its slash as an operator, so the
    /// lookahead is dropped and the literal is scanned again from the slash.
    /// A template literal, whose opening backtick is the current token. Each substitution is an
    /// expression between a `${` and the `}` that closes it.
    fn template_literal(&mut self) -> Result<Expr, SourceError> {
        let mut quasis: Vec<Rc<[u16]>> = Vec::new();
        let mut substitutions = Vec::new();
        let mut opening = self.current().clone();
        loop {
            let (units, tail) = self.template_chunk(&opening)?;
            push(&mut quasis, units.into())?;
            if tail {
                break;
            }
            push(&mut substitutions, self.expression(true)?)?;
            if !self.at_punct(P::RBrace) {
                return Err(self.syntax("expected '}' in template literal"));
            }
            opening = self.current().clone();
        }
        Ok(Expr::Template(Box::new(TemplateLiteral {
            quasis: exact(quasis),
            substitutions: exact(substitutions),
        })))
    }

    /// A tagged template after its tag, which is the current token's backtick.
    fn tagged_template(&mut self, tag: Expr, pos: Pos) -> Result<Expr, SourceError> {
        let mut cooked = Vec::new();
        let mut raw = Vec::new();
        let mut substitutions = Vec::new();
        let mut opening = self.current().clone();
        loop {
            let (chunk_cooked, chunk_raw, tail) = self.tagged_chunk(&opening)?;
            push(
                &mut cooked,
                chunk_cooked.map(|units| -> Rc<[u16]> { units.into() }),
            )?;
            push(&mut raw, Rc::from(chunk_raw))?;
            if tail {
                break;
            }
            push(&mut substitutions, self.expression(true)?)?;
            if !self.at_punct(P::RBrace) {
                return Err(self.syntax("expected '}' in template literal"));
            }
            opening = self.current().clone();
        }
        Ok(Expr::TaggedTemplate(Box::new(TaggedTemplate {
            tag,
            pos,
            cooked,
            raw,
            substitutions,
        })))
    }

    /// Scans a chunk of a tagged template after `after`, as `template_chunk` does for an untagged one.
    fn tagged_chunk(&mut self, after: &Token) -> Result<TemplateChunk, SourceError> {
        self.ahead.clear();
        self.lex_error = None;
        self.lexer.reset_to(after.start + 1);
        let chunk = self.lexer.scan_tagged_template()?;
        self.prev_end = self.lexer.offset();
        self.exhausted = false;
        self.fill(1);
        Ok(chunk)
    }

    /// Scans the chunk after `after`, a backtick or a closing brace, and leaves the token after
    /// the chunk current.
    fn template_chunk(&mut self, after: &Token) -> Result<(Vec<u16>, bool), SourceError> {
        self.ahead.clear();
        self.lex_error = None;
        self.lexer.reset_to(after.start + 1);
        let chunk = self.lexer.scan_template()?;
        self.prev_end = self.lexer.offset();
        self.exhausted = false;
        self.fill(1);
        Ok(chunk)
    }

    fn regexp_literal(&mut self) -> Result<Expr, SourceError> {
        let token = self.current().clone();
        self.ahead.clear();
        // A lookahead past the slash may have lexed the body as tokens and failed; that error
        // belongs to the tokens the body was never meant to be.
        self.lex_error = None;
        self.lexer.reset_to(token.start);
        let (pattern, flags) = self.lexer.scan_regex()?;
        self.prev_end = self.lexer.offset();
        self.exhausted = false;
        // The buffer must hold the current token and one lookahead again.
        self.fill(1);
        let Some(parsed) = crate::regexp::Flags::parse(&flags) else {
            return Err(self.syntax("Invalid regular expression flags"));
        };
        if crate::regexp::check(&pattern, parsed).is_err() {
            return Err(self.syntax("Invalid regular expression"));
        }
        Ok(Expr::RegExp(Rc::new(RegExpLiteral {
            pattern: pattern.into(),
            flags: flags.into(),
        })))
    }

    /// The source text from `start` to the end of the last consumed token.
    fn span_from(&self, start: u32) -> SourceSpan {
        SourceSpan {
            start,
            end: self.prev_end.max(start),
        }
    }

    fn syntax(&self, message: &'static str) -> SourceError {
        self.error_at(SourceErrorKind::Syntax, message)
    }

    fn expect_punct(&mut self, punct: P, message: &'static str) -> PResult<()> {
        if self.eat_punct(punct) {
            Ok(())
        } else {
            Err(self.syntax(message))
        }
    }

    fn enter(&mut self) -> PResult<()> {
        self.depth += 1;
        if self.depth > MAX_NESTING_DEPTH || self.stack.exhausted() {
            return Err(self.syntax(NESTING_TOO_DEEP));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn consume_semicolon(&mut self) -> PResult<()> {
        if self.eat_punct(P::Semicolon) {
            return Ok(());
        }
        if self.at_punct(P::RBrace) || self.at(&Tok::Eof) || self.current().newline_before {
            return Ok(());
        }
        Err(self.syntax("expected ';'"))
    }

    fn identifier(&mut self) -> PResult<(Name, Pos)> {
        let pos = self.pos();
        match &self.current().tok {
            Tok::Ident(name) if &**name == "await" && self.await_reserved_here() => {
                Err(self.syntax("'await' is not a valid identifier in async code"))
            }
            Tok::Ident(name) => {
                let name = Rc::clone(name);
                self.check_strict_binding(&name, pos)?;
                self.advance();
                Ok((name, pos))
            }
            // Outside a generator, `yield` is an ordinary identifier.
            Tok::Keyword(Kw::Yield) if !self.in_generator && !self.strict => {
                self.advance();
                Ok((Rc::from("yield"), pos))
            }
            Tok::Keyword(Kw::Let) if !self.strict => {
                self.advance();
                Ok((Rc::from("let"), pos))
            }
            Tok::EscapedWord(_) => match self.escaped_identifier() {
                Some(name) => {
                    self.advance();
                    Ok((name, pos))
                }
                None => Err(self.syntax("expected identifier")),
            },
            _ => Err(self.syntax("expected identifier")),
        }
    }

    fn property_name(&mut self) -> PResult<Name> {
        let name: Name = match &self.current().tok {
            Tok::Ident(name) | Tok::EscapedWord(name) => Rc::clone(name),
            Tok::Keyword(keyword) => Rc::from(kw_text(*keyword)),
            Tok::Punct(P::Hash) => {
                return Err(
                    self.syntax("a private name is only valid as a class member or after '.'")
                );
            }
            _ => return Err(self.syntax("expected property name")),
        };
        self.advance();
        Ok(name)
    }

    // ---------------------------------------------------------------- statements

    fn statement(&mut self) -> PResult<Stmt> {
        self.enter()?;
        let result = self.statement_inner();
        self.leave();
        result
    }

    /// A Statement position (an `if` branch, loop body or label body) is not a statement
    /// list: lexical declarations there are early errors.
    fn single_statement(&mut self) -> PResult<Stmt> {
        if let Some(statement) = self.let_identifier_statement()? {
            return Ok(statement);
        }
        if self.at_kw(Kw::Let) || self.at_kw(Kw::Const) || self.at_any_using_declaration() {
            return Err(self.syntax("lexical declaration requires a block"));
        }
        if self.at_kw(Kw::Function) || self.at_async_function() {
            return Err(self.syntax("a function declaration is not allowed in this statement"));
        }
        self.reject_declaration_in_statement_position()?;
        self.statement()
    }

    /// Early errors shared by every Statement position: a class declaration is not a
    /// Statement, and IsLabelledFunction(Statement) must be false.
    fn reject_declaration_in_statement_position(&mut self) -> PResult<()> {
        if self.at_kw(Kw::Class) || self.at_punct(P::At) {
            return Err(self.syntax("a class declaration is not allowed in this statement"));
        }
        if self.at_labelled_function() {
            return Err(self.syntax("a labelled function is not allowed in this statement"));
        }
        Ok(())
    }

    /// Whether a chain of labels followed by `function` starts at the current token.
    fn at_labelled_function(&mut self) -> bool {
        let mut offset = 0;
        loop {
            self.fill(offset + 1);
            let label = matches!(
                self.peek_tok(offset),
                Tok::Ident(_) | Tok::EscapedWord(_) | Tok::Keyword(Kw::Yield | Kw::Let)
            );
            if !(label && *self.peek_tok(offset + 1) == Tok::Punct(P::Colon)) {
                return offset > 0 && matches!(self.peek_tok(offset), Tok::Keyword(Kw::Function));
            }
            offset += 2;
        }
    }

    /// The branch of an `if`, which may be a plain function declaration in sloppy code (Annex B),
    /// but never an async or generator one.
    fn if_branch(&mut self) -> PResult<Stmt> {
        let generator = self.at_kw(Kw::Function) && matches!(self.peek_tok(1), Tok::Punct(P::Star));
        if self.at_async_function() || generator {
            return Err(
                self.syntax("a generator or async function declaration is not allowed here")
            );
        }
        if self.at_kw(Kw::Function) && self.strict {
            return Err(self.syntax("in strict code a function declaration is not allowed here"));
        }
        if let Some(statement) = self.let_identifier_statement()? {
            return Ok(statement);
        }
        if self.at_kw(Kw::Let) || self.at_kw(Kw::Const) || self.at_any_using_declaration() {
            return Err(self.syntax("lexical declaration requires a block"));
        }
        self.reject_declaration_in_statement_position()?;
        // Annex B treats a plain function branch as if it were in a block, so it is one.
        if self.at_kw(Kw::Function) {
            let function = self.statement()?;
            return Ok(Stmt::Block(vec![function]));
        }
        self.statement()
    }

    /// The body of a label: a plain function declaration is allowed in sloppy code (Annex B).
    fn label_body(&mut self) -> PResult<Stmt> {
        let plain = self.at_kw(Kw::Function) && !matches!(self.peek_tok(1), Tok::Punct(P::Star));
        if plain && !self.strict {
            return self.statement();
        }
        // A nested label is itself a LabelledItem; its own body is checked when it is parsed.
        if self.at_labelled_function() {
            return self.statement();
        }
        self.single_statement()
    }

    /// Whether the current token starts `async function` on one line.
    fn at_async_function(&mut self) -> bool {
        self.at_word("async")
            && matches!(self.peek_tok(1), Tok::Keyword(Kw::Function))
            && !self.newline_before_peek(1)
    }

    fn statement_inner(&mut self) -> PResult<Stmt> {
        let tok = self.current().tok.clone();
        match tok {
            Tok::Punct(P::LBrace) => Ok(Stmt::Block(self.block()?)),
            Tok::Punct(P::Semicolon) => {
                self.advance();
                Ok(Stmt::Empty)
            }
            Tok::Keyword(Kw::Var) => self.declaration_statement(DeclKind::Var),
            Tok::Keyword(Kw::Let) if self.let_starts_declaration() => {
                self.declaration_statement(DeclKind::Let)
            }
            Tok::Keyword(Kw::Const) => self.declaration_statement(DeclKind::Const),
            Tok::Ident(_) if self.at_using_declaration(0, false) => {
                self.using_declaration(Dispose::Sync)
            }
            Tok::Ident(_) if self.at_await_using_declaration() => {
                self.using_declaration(Dispose::Async)
            }
            Tok::Ident(name)
                if &*name == "async"
                    && !self.current().escaped
                    && matches!(self.peek_tok(1), Tok::Keyword(Kw::Function))
                    && !self.newline_before_peek(1) =>
            {
                self.advance();
                let function = self.function(false, true)?;
                if function.name.is_none() {
                    return Err(self.syntax("function declaration requires a name"));
                }
                Ok(Stmt::Function(function))
            }
            Tok::Keyword(Kw::Function) => {
                let function = self.function(false, false)?;
                if function.name.is_none() {
                    return Err(self.syntax("function declaration requires a name"));
                }
                Ok(Stmt::Function(function))
            }
            Tok::Keyword(Kw::If) => {
                self.advance();
                self.expect_punct(P::LParen, "expected '(' after if")?;
                let test = self.expression(true)?;
                self.expect_punct(P::RParen, "expected ')'")?;
                let consequent = Box::new(self.if_branch()?);
                let alternate = if self.at_kw(Kw::Else) {
                    self.advance();
                    Some(Box::new(self.if_branch()?))
                } else {
                    None
                };
                Ok(Stmt::If(test, consequent, alternate))
            }
            Tok::Keyword(Kw::While) => {
                self.advance();
                self.expect_punct(P::LParen, "expected '(' after while")?;
                let test = self.expression(true)?;
                self.expect_punct(P::RParen, "expected ')'")?;
                let body = self.loop_body()?;
                Ok(Stmt::While(test, Box::new(body)))
            }
            Tok::Keyword(Kw::Do) => {
                self.advance();
                let body = self.loop_body()?;
                if !self.at_kw(Kw::While) {
                    return Err(self.syntax("expected 'while'"));
                }
                self.advance();
                self.expect_punct(P::LParen, "expected '('")?;
                let test = self.expression(true)?;
                self.expect_punct(P::RParen, "expected ')'")?;
                self.eat_punct(P::Semicolon);
                Ok(Stmt::DoWhile(Box::new(body), test))
            }
            Tok::Keyword(Kw::For) => self.for_statement(),
            Tok::Keyword(Kw::Return) => {
                if self.in_static_block {
                    return Err(self.syntax("'return' is not allowed in a class static block"));
                }
                if !self.in_function {
                    return Err(self.syntax("return outside function"));
                }
                self.advance();
                let value = if self.at_punct(P::Semicolon)
                    || self.at_punct(P::RBrace)
                    || self.at(&Tok::Eof)
                    || self.current().newline_before
                {
                    None
                } else {
                    Some(self.expression(true)?)
                };
                self.consume_semicolon()?;
                Ok(Stmt::Return(value))
            }
            Tok::Keyword(Kw::Break | Kw::Continue) => {
                let is_break = matches!(tok, Tok::Keyword(Kw::Break));
                let pos = self.pos();
                self.advance();
                let label = match &self.current().tok {
                    Tok::Ident(name) if !self.current().newline_before => {
                        let name = Rc::clone(name);
                        if !self.labels.contains(&name) {
                            return Err(self.syntax("undefined label"));
                        }
                        self.advance();
                        Some(name)
                    }
                    _ => None,
                };
                let breakable = self.loop_depth > 0 || (is_break && self.switch_depth > 0);
                if label.is_none() && !breakable && (!is_break || self.labels.is_empty()) {
                    return Err(self.syntax(if is_break {
                        "illegal break statement"
                    } else {
                        "illegal continue statement"
                    }));
                }
                self.consume_semicolon()?;
                Ok(if is_break {
                    Stmt::Break(label, pos)
                } else {
                    Stmt::Continue(label, pos)
                })
            }
            Tok::Keyword(Kw::Throw) => {
                self.advance();
                if self.current().newline_before {
                    return Err(self.syntax("illegal newline after throw"));
                }
                let value = self.expression(true)?;
                self.consume_semicolon()?;
                Ok(Stmt::Throw(value))
            }
            Tok::Keyword(Kw::Try) => self.try_statement(),
            Tok::Keyword(Kw::Debugger) => {
                self.advance();
                self.consume_semicolon()?;
                Ok(Stmt::Empty)
            }
            Tok::Keyword(Kw::Class) => self.class_declaration(),
            Tok::Punct(P::At) => {
                self.class_decorators()?;
                self.class_declaration()
            }
            Tok::Keyword(Kw::Switch) => self.switch_statement(),
            Tok::Keyword(Kw::With) => self.with_statement(),
            // A Script has no import or export declarations: only an `import(...)` call
            // expression may begin a statement.
            Tok::Keyword(Kw::Export) => {
                Err(self.syntax("import and export declarations are only valid in modules"))
            }
            Tok::Keyword(Kw::Import)
                if !matches!(self.peek_tok(1), Tok::Punct(P::LParen | P::Dot)) =>
            {
                Err(self.syntax("import and export declarations are only valid in modules"))
            }
            Tok::Ident(name) if *self.peek_tok(1) == Tok::Punct(P::Colon) => {
                if &*name == "await" && self.await_reserved_here() {
                    return Err(self.syntax("'await' is not a valid label here"));
                }
                // A label is a LabelIdentifier, so a reserved word cannot be one.
                if (self.strict && Self::is_strict_reserved(&name)) || &*name == "enum" {
                    return Err(self.syntax("a reserved word may not be used as a label"));
                }
                let name: Name = Rc::from(&*name);
                self.advance();
                self.advance();
                if self.labels.contains(&name) {
                    return Err(self.syntax("duplicate label"));
                }
                self.labels.push(Rc::clone(&name));
                let body = self.label_body();
                self.labels.pop();
                Ok(labelled(name, body?))
            }
            Tok::EscapedWord(_) | Tok::Keyword(Kw::Yield | Kw::Let)
                if self.at_identifier_reference() && *self.peek_tok(1) == Tok::Punct(P::Colon) =>
            {
                let (name, _) = self.identifier()?;
                self.advance();
                if self.labels.contains(&name) {
                    return Err(self.syntax("duplicate label"));
                }
                self.labels.push(Rc::clone(&name));
                let body = self.label_body();
                self.labels.pop();
                Ok(labelled(name, body?))
            }
            _ => {
                let expr = self.expression(true)?;
                self.consume_semicolon()?;
                Ok(Stmt::Expr(expr))
            }
        }
    }

    /// A `with` statement. The compiler rejects it in strict code.
    fn with_statement(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.advance();
        self.expect_punct(P::LParen, "expected '(' after with")?;
        let object = self.expression(true)?;
        self.expect_punct(P::RParen, "expected ')'")?;
        let body = self.single_statement()?;
        Ok(Stmt::With(Box::new(object), Box::new(body), pos))
    }

    fn loop_body(&mut self) -> PResult<Stmt> {
        self.loop_depth += 1;
        let body = self.single_statement();
        self.loop_depth -= 1;
        body
    }

    /// A name bound by a `let` or `const` loop head may not also be var-declared in the body
    /// (ECMA-262 14.7.4.1, 14.7.5.1).
    fn check_loop_var_conflicts(&self, lexical: &[(Name, Pos)], body: &Stmt) -> PResult<()> {
        if lexical.is_empty() {
            return Ok(());
        }
        let mut vars = Vec::new();
        crate::compiler::collect_var_names_stmt(body, &mut vars);
        match vars
            .iter()
            .find(|(name, _)| lexical.iter().any(|(bound, _)| bound == name))
        {
            Some((_, pos)) => Err(SourceError::at(
                SourceErrorKind::Syntax,
                "a var declaration conflicts with a lexical loop binding",
                pos.offset,
            )),
            None => Ok(()),
        }
    }

    fn switch_statement(&mut self) -> PResult<Stmt> {
        self.advance();
        self.expect_punct(P::LParen, "expected '(' after switch")?;
        let discriminant = self.expression(true)?;
        self.expect_punct(P::RParen, "expected ')'")?;
        self.expect_punct(P::LBrace, "expected '{'")?;
        let mut cases = Vec::new();
        let mut has_default = false;
        self.switch_depth += 1;
        while !self.eat_punct(P::RBrace) {
            let test = if self.at_kw(Kw::Case) {
                self.advance();
                Some(self.expression(true)?)
            } else if self.at_kw(Kw::Default) {
                if has_default {
                    return Err(self.syntax("more than one default clause in switch"));
                }
                has_default = true;
                self.advance();
                None
            } else {
                return Err(self.syntax("expected 'case' or 'default'"));
            };
            self.expect_punct(P::Colon, "expected ':' after case")?;
            let mut body = Vec::new();
            // A case clause's statement list may not hold `using` declarations.
            let saved_using = core::mem::replace(&mut self.using_allowed, false);
            while !(self.at_kw(Kw::Case) || self.at_kw(Kw::Default) || self.at_punct(P::RBrace)) {
                if self.at(&Tok::Eof) {
                    self.using_allowed = saved_using;
                    return Err(self.syntax("expected '}'"));
                }
                match self.statement() {
                    Ok(statement) => push(&mut body, statement)?,
                    Err(error) => {
                        self.using_allowed = saved_using;
                        return Err(error);
                    }
                }
            }
            self.using_allowed = saved_using;
            let body = exact(body);
            push(&mut cases, SwitchCase { test, body })?;
        }
        self.switch_depth -= 1;
        Ok(Stmt::Switch(Box::new(SwitchStmt {
            discriminant,
            cases,
        })))
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.expect_punct(P::LBrace, "expected '{'")?;
        let saved_using = core::mem::replace(&mut self.using_allowed, true);
        let body = self.block_statements();
        self.using_allowed = saved_using;
        let body = body?;
        self.advance();
        Ok(body)
    }

    fn block_statements(&mut self) -> PResult<Vec<Stmt>> {
        let mut body = Vec::new();
        while !self.at_punct(P::RBrace) {
            if self.at(&Tok::Eof) {
                return Err(self.syntax("expected '}'"));
            }
            let statement = self.statement()?;
            add(&mut body, statement)?;
        }
        Ok(exact(body))
    }

    fn declarators(&mut self, kind: DeclKind, allow_in: bool) -> PResult<Vec<Declarator>> {
        self.declarators_disposing(kind, allow_in, Dispose::None)
    }

    /// The bindings of a declaration; `dispose` marks a `using` or `await using` one, which
    /// binds plain names only.
    fn declarators_disposing(
        &mut self,
        kind: DeclKind,
        allow_in: bool,
        dispose: Dispose,
    ) -> PResult<Vec<Declarator>> {
        // Most declarations have one name.
        let mut declarators = Vec::with_capacity(1);
        loop {
            let pos = self.pos();
            let target = if self.at_punct(P::LBracket) || self.at_punct(P::LBrace) {
                if dispose != Dispose::None {
                    return Err(self.syntax("a using declaration may not bind a pattern"));
                }
                Binding::Pattern(self.binding_pattern()?)
            } else {
                Binding::Name(self.identifier()?.0)
            };
            if kind != DeclKind::Var {
                let binds_let = match &target {
                    Binding::Name(name) => &**name == "let",
                    Binding::Pattern(pattern) => {
                        let mut names = Vec::new();
                        pattern.bound_names(&mut names);
                        names.iter().any(|(name, _)| &**name == "let")
                    }
                };
                if binds_let {
                    return Err(self.syntax("'let' may not be bound by a lexical declaration"));
                }
            }
            let init = if self.eat_punct(P::Assign) {
                Some(self.assignment(allow_in)?)
            } else {
                None
            };
            if allow_in && init.is_none() && matches!(target, Binding::Pattern(_)) {
                return Err(self.syntax("missing initializer in destructuring declaration"));
            }
            let end = self.pos().offset;
            let declarator = Declarator {
                target,
                init,
                pos,
                end,
                dispose,
            };
            push(&mut declarators, declarator)?;
            if !self.eat_punct(P::Comma) {
                break;
            }
        }
        if kind == DeclKind::Const && allow_in && declarators.iter().any(|d| d.init.is_none()) {
            return Err(self.syntax("missing initializer in const declaration"));
        }
        Ok(declarators)
    }

    /// Whether the token at `offset` starts a `using` declaration: `using`, then a binding
    /// identifier on the same line. In a `for` head, `using of` declares `of` only when an
    /// initializer follows, as in `for (using of = x;;)`.
    fn at_using_declaration(&mut self, offset: usize, for_head: bool) -> bool {
        self.fill(offset + 2);
        let at_using = matches!(self.peek_tok(offset), Tok::Ident(name) if &**name == "using")
            && !self.ahead.get(offset).is_some_and(|token| token.escaped);
        if !at_using || self.newline_before_peek(offset + 1) {
            return false;
        }
        match self.peek_tok(offset + 1) {
            Tok::Ident(name) if for_head && &**name == "of" => {
                *self.peek_tok(offset + 2) == Tok::Punct(P::Assign)
            }
            Tok::Ident(name) => &**name != "await" || !self.await_reserved_here(),
            Tok::EscapedWord(_) | Tok::Keyword(Kw::Yield | Kw::Let) => true,
            _ => false,
        }
    }

    /// Whether `await using` followed by a binding identifier, all on one line, starts here in
    /// an async body. Unlike plain `using`, `await using of` declares `of` in a `for` head too.
    fn at_await_using_declaration(&mut self) -> bool {
        if !self.in_async || !self.at(&Tok::Ident("await".into())) || self.current().escaped {
            return false;
        }
        self.fill(2);
        if self.newline_before_peek(1) {
            return false;
        }
        self.at_using_declaration(1, false)
    }

    fn at_any_using_declaration(&mut self) -> bool {
        self.at_using_declaration(0, false) || self.at_await_using_declaration()
    }

    /// A `using` or `await using` declaration statement, which must be in a block or a function
    /// body and initialize each of its names.
    fn using_declaration(&mut self, dispose: Dispose) -> PResult<Stmt> {
        if !self.using_allowed {
            return Err(self.syntax("a using declaration must be inside a block"));
        }
        if dispose == Dispose::Async {
            if !self.in_function {
                self.module_await = true;
            }
            self.advance();
        }
        self.advance();
        let declarators = self.declarators_disposing(DeclKind::Const, true, dispose)?;
        self.consume_semicolon()?;
        Ok(Stmt::Decl(DeclKind::Const, declarators))
    }

    fn declaration_statement(&mut self, kind: DeclKind) -> PResult<Stmt> {
        self.advance();
        let declarators = self.declarators(kind, true)?;
        self.consume_semicolon()?;
        Ok(Stmt::Decl(kind, declarators))
    }

    fn for_statement(&mut self) -> PResult<Stmt> {
        self.advance();
        if !matches!(&self.current().tok, Tok::Ident(name) if &**name == "await") {
            return self.for_loop(false);
        }
        if !self.in_async {
            return Err(self.syntax("'for await' is only valid in an async function"));
        }
        if !self.in_function {
            self.module_await = true;
        }
        self.advance();
        match self.for_loop(true)? {
            Stmt::ForIn(mut node) if node.of => {
                node.is_await = true;
                Ok(Stmt::ForIn(node))
            }
            _ => Err(self.syntax("'for await' needs an 'of' loop")),
        }
    }

    fn for_loop(&mut self, is_await: bool) -> PResult<Stmt> {
        self.expect_punct(P::LParen, "expected '(' after for")?;
        let dispose = if self.at_using_declaration(0, true) {
            Dispose::Sync
        } else if self.at_await_using_declaration() {
            if !self.in_function {
                self.module_await = true;
            }
            Dispose::Async
        } else {
            Dispose::None
        };
        if dispose != Dispose::None {
            return self.for_using(dispose);
        }
        let let_declaration = self.let_starts_declaration();
        let init = match self.current().tok {
            Tok::Punct(P::Semicolon) => None,
            Tok::Keyword(keyword @ (Kw::Var | Kw::Let | Kw::Const))
                if keyword != Kw::Let || let_declaration =>
            {
                self.advance();
                let kind = match keyword {
                    Kw::Var => DeclKind::Var,
                    Kw::Let => DeclKind::Let,
                    _ => DeclKind::Const,
                };
                let mut declarators = self.declarators(kind, false)?;
                if self.at_kw(Kw::In) {
                    let [declarator] = declarators.as_slice() else {
                        return Err(self.syntax("a for-in loop declares exactly one binding"));
                    };
                    if declarator.init.is_some() {
                        // Annex B keeps the initializer only for a plain `var` name in sloppy code.
                        if !matches!(kind, DeclKind::Var)
                            || self.strict
                            || !matches!(declarator.target, Binding::Name(_))
                        {
                            return Err(
                                self.syntax("a for-in binding cannot have an initializer here")
                            );
                        }
                        let declarator = declarators.swap_remove(0);
                        let (Binding::Name(name), Some(init)) =
                            (declarator.target, declarator.init)
                        else {
                            return Err(self.syntax("a for-in binding cannot have an initializer"));
                        };
                        let assign = Expr::Assign {
                            op: None,
                            target: Box::new(Expr::Ident(Rc::clone(&name), declarator.pos)),
                            value: Box::new(init),
                        };
                        self.advance();
                        let target = ForInTarget::Decl(kind, name, declarator.pos);
                        let mut stmt = self.for_in_rest(target, false)?;
                        if let Stmt::ForIn(node) = &mut stmt {
                            node.init = Some(assign);
                        }
                        return Ok(stmt);
                    }
                    let declarator = declarators.swap_remove(0);
                    let target = match declarator.target {
                        Binding::Name(name) => ForInTarget::Decl(kind, name, declarator.pos),
                        Binding::Pattern(pattern) => ForInTarget::Pattern(kind, pattern),
                    };
                    self.advance();
                    return self.for_in_rest(target, false);
                }
                if self.at_word("of") {
                    let [declarator] = declarators.as_slice() else {
                        return Err(self.syntax("a for-of loop declares exactly one binding"));
                    };
                    if declarator.init.is_some() {
                        return Err(self.syntax("a for-of binding may not have an initializer"));
                    }
                    let declarator = declarators.swap_remove(0);
                    let target = match declarator.target {
                        Binding::Name(name) => ForInTarget::Decl(kind, name, declarator.pos),
                        Binding::Pattern(pattern) => ForInTarget::Pattern(kind, pattern),
                    };
                    self.advance();
                    return self.for_in_rest(target, true);
                }
                if kind == DeclKind::Const && declarators.iter().any(|d| d.init.is_none()) {
                    return Err(self.syntax("missing initializer in const declaration"));
                }
                Some(ForInit::Decl(kind, declarators))
            }
            _ => {
                // `for (async of` is excluded by a lookahead restriction, except in for-await.
                let async_of = !is_await
                    && self.at_word("async")
                    && matches!(self.peek_tok(1), Tok::Ident(name) if &**name == "of");
                let cover_mark = self.cover_errors.len();
                let head_start = self.current().start;
                let mut expr = self.expression(false)?;
                if async_of && self.at_word("of") {
                    return Err(self.syntax("'for (async of' is not a valid for-of head"));
                }
                if self.at_kw(Kw::In) {
                    if matches!(expr, Expr::Array(..) | Expr::Object(..)) {
                        self.check_patternable(head_start)?;
                        let pattern = self.assignment_pattern(&mut expr)?;
                        self.cover_errors.truncate(cover_mark);
                        self.advance();
                        return self.for_in_rest(ForInTarget::Destructure(pattern), false);
                    }
                    self.check_strict_target(&expr)?;
                    if !self.is_simple_target(&expr) {
                        return Err(self.invalid_target(&expr, "invalid for-in target"));
                    }
                    self.advance();
                    return self.for_in_rest(ForInTarget::Target(expr), false);
                }
                if self.at_word("of") {
                    if matches!(expr, Expr::Array(..) | Expr::Object(..)) {
                        self.check_patternable(head_start)?;
                        let pattern = self.assignment_pattern(&mut expr)?;
                        self.cover_errors.truncate(cover_mark);
                        self.advance();
                        return self.for_in_rest(ForInTarget::Destructure(pattern), true);
                    }
                    self.check_strict_target(&expr)?;
                    if !self.is_simple_target(&expr) {
                        return Err(self.invalid_target(&expr, "invalid for-of target"));
                    }
                    self.advance();
                    return self.for_in_rest(ForInTarget::Target(expr), true);
                }
                Some(ForInit::Expr(expr))
            }
        };
        self.for_classic(init)
    }

    /// The rest of a `for (init; test; update)` loop, after its init.
    fn for_classic(&mut self, init: Option<ForInit>) -> PResult<Stmt> {
        self.expect_punct(P::Semicolon, "expected ';' in for")?;
        let test = if self.at_punct(P::Semicolon) {
            None
        } else {
            Some(self.expression(true)?)
        };
        self.expect_punct(P::Semicolon, "expected ';' in for")?;
        let update = if self.at_punct(P::RParen) {
            None
        } else {
            Some(self.expression(true)?)
        };
        self.expect_punct(P::RParen, "expected ')' in for")?;
        let body = self.loop_body()?;
        if let Some(ForInit::Decl(DeclKind::Let | DeclKind::Const, declarators)) = &init {
            let mut lexical = Vec::new();
            for declarator in declarators {
                declarator.bound_names(&mut lexical);
            }
            self.check_loop_var_conflicts(&lexical, &body)?;
        }
        Ok(Stmt::For(Box::new(ForStmt {
            init,
            test,
            update,
            body,
        })))
    }

    /// A `for` loop whose head declares `using` (or `await using`) bindings: a `for`-`of` loop
    /// that disposes each value after its iteration, or a `for (;;)` loop that disposes its
    /// bindings when it completes.
    fn for_using(&mut self, dispose: Dispose) -> PResult<Stmt> {
        if dispose == Dispose::Async {
            self.advance();
        }
        self.advance();
        let mut declarators = self.declarators_disposing(DeclKind::Const, false, dispose)?;
        if self.at_kw(Kw::In) {
            return Err(self.syntax("a for-in loop may not declare using bindings"));
        }
        if self.at_word("of") {
            let [declarator] = declarators.as_slice() else {
                return Err(self.syntax("a for-of loop declares exactly one binding"));
            };
            if declarator.init.is_some() {
                return Err(self.syntax("a for-of binding may not have an initializer"));
            }
            let declarator = declarators.swap_remove(0);
            let Binding::Name(name) = declarator.target else {
                return Err(self.syntax("a using declaration may not bind a pattern"));
            };
            self.advance();
            let target = ForInTarget::Decl(DeclKind::Const, name, declarator.pos);
            return match self.for_in_rest(target, true)? {
                Stmt::ForIn(mut node) => {
                    node.dispose = dispose;
                    Ok(Stmt::ForIn(node))
                }
                _ => Err(self.syntax("internal parser error: for-of")),
            };
        }
        if declarators.iter().any(|d| d.init.is_none()) {
            return Err(self.syntax("missing initializer in using declaration"));
        }
        self.for_classic(Some(ForInit::Decl(DeclKind::Const, declarators)))
    }

    /// The object and body of a `for`-`in` loop, after its target and the `in` keyword.
    fn for_in_rest(&mut self, target: ForInTarget, of: bool) -> PResult<Stmt> {
        // The object of a for-of loop is an AssignmentExpression, not a comma expression.
        let object = if of {
            self.assignment(true)?
        } else {
            self.expression(true)?
        };
        self.expect_punct(P::RParen, "expected ')' after for-in object")?;
        let body = self.loop_body()?;
        let mut lexical = Vec::new();
        match &target {
            ForInTarget::Decl(DeclKind::Let | DeclKind::Const, name, pos) => {
                push(&mut lexical, (Rc::clone(name), *pos))?;
            }
            ForInTarget::Pattern(DeclKind::Let | DeclKind::Const, pattern) => {
                pattern.bound_names(&mut lexical);
            }
            _ => {}
        }
        self.check_loop_var_conflicts(&lexical, &body)?;
        Ok(Stmt::ForIn(Box::new(ForInStmt {
            target,
            object,
            body,
            of,
            is_await: false,
            dispose: Dispose::None,
            init: None,
        })))
    }

    fn try_statement(&mut self) -> PResult<Stmt> {
        self.advance();
        let block = self.block()?;
        let (param, handler) = if self.at_kw(Kw::Catch) {
            self.advance();
            let param = if self.eat_punct(P::LParen) {
                let param = self.binding_element()?;
                self.expect_punct(P::RParen, "expected ')'")?;
                Some(param)
            } else {
                None
            };
            let pos = self.pos();
            let handler = self.block()?;
            if let Some(param) = &param {
                // The catch parameter's names may not be lexically declared in its block.
                let mut names = Vec::new();
                param.bound_names(&mut names);
                let lexical = crate::compiler::lexical_names(&handler);
                if names.iter().any(|(name, _)| lexical.contains(name)) {
                    return Err(SourceError::at(
                        SourceErrorKind::Syntax,
                        "a catch parameter is redeclared in its block",
                        pos.offset,
                    ));
                }
            }
            (param, Some(handler))
        } else {
            (None, None)
        };
        let finalizer = if self.at_kw(Kw::Finally) {
            self.advance();
            Some(self.block()?)
        } else {
            None
        };
        if handler.is_none() && finalizer.is_none() {
            return Err(self.syntax("expected catch"));
        }
        Ok(Stmt::Try(Box::new(TryStmt {
            block,
            param,
            handler,
            finalizer,
        })))
    }

    /// Detect a Use Strict Directive anywhere in the initial Directive Prologue.
    /// Every preceding statement must consist of a standalone string literal; in particular,
    /// a string followed by a call/member/operator token is an expression, not a directive.
    fn starts_with_use_strict(&mut self, mut offset: usize) -> bool {
        loop {
            self.fill(offset + 1);
            let Some(token) = self.ahead.get(offset) else {
                return false;
            };
            let Tok::Str(_) = &token.tok else {
                return false;
            };
            // Only the raw spelling counts; escaped spellings that cook to the
            // same value are not Use Strict Directives.
            let directive =
                !token.legacy && self.lexer.is_unescaped_use_strict_literal(token.start);
            let next = self.peek_tok(offset + 1);
            let semicolon = matches!(next, Tok::Punct(P::Semicolon));
            let end = matches!(next, Tok::Punct(P::RBrace) | Tok::Eof);
            let newline = self
                .ahead
                .get(offset + 1)
                .is_some_and(|next| next.newline_before);
            let punctuation_continues = matches!(
                next,
                Tok::Punct(
                    P::LParen
                        | P::LBracket
                        | P::Dot
                        | P::QuestionDot
                        | P::Plus
                        | P::Minus
                        | P::Star
                        | P::StarStar
                        | P::Slash
                        | P::Percent
                        | P::Shl
                        | P::Shr
                        | P::UShr
                        | P::Lt
                        | P::Gt
                        | P::Le
                        | P::Ge
                        | P::EqEq
                        | P::NotEq
                        | P::EqEqEq
                        | P::NotEqEq
                        | P::Amp
                        | P::Pipe
                        | P::Caret
                        | P::AmpAmp
                        | P::PipePipe
                        | P::QuestionQuestion
                        | P::Question
                        | P::Assign
                        | P::PlusAssign
                        | P::MinusAssign
                        | P::StarAssign
                        | P::StarStarAssign
                        | P::SlashAssign
                        | P::PercentAssign
                        | P::AmpAssign
                        | P::PipeAssign
                        | P::CaretAssign
                        | P::AmpAmpAssign
                        | P::PipePipeAssign
                        | P::QuestionQuestionAssign
                        | P::Comma
                        | P::Backtick
                )
            );
            let can_continue =
                punctuation_continues || matches!(next, Tok::Keyword(Kw::In | Kw::Instanceof));
            if !semicolon && !end && (!newline || can_continue) {
                return false;
            }
            if directive {
                return true;
            }
            offset += if semicolon { 2 } else { 1 };
        }
    }

    fn function_body(&mut self, generator: bool, is_async: bool) -> PResult<Vec<Stmt>> {
        let saved = (
            self.in_function,
            self.loop_depth,
            self.switch_depth,
            core::mem::take(&mut self.labels),
        );
        let saved_strict = self.strict;
        if self.at_punct(P::LBrace) && self.starts_with_use_strict(1) {
            self.strict = true;
        }
        let saved_arrow_params = core::mem::replace(&mut self.arrow_params, false);
        let static_block = core::mem::take(&mut self.static_block_pending);
        let saved_static_block = core::mem::replace(&mut self.in_static_block, static_block);
        self.in_function = true;
        let saved_generator = core::mem::replace(&mut self.in_generator, generator);
        let saved_async = core::mem::replace(&mut self.in_async, is_async);
        self.loop_depth = 0;
        self.switch_depth = 0;
        let body = self.block();
        self.in_static_block = saved_static_block;
        self.arrow_params = saved_arrow_params;
        self.strict = saved_strict;
        self.in_async = saved_async;
        self.in_generator = saved_generator;
        self.in_function = saved.0;
        self.loop_depth = saved.1;
        self.switch_depth = saved.2;
        self.labels = saved.3;
        body
    }

    /// The body of a non-arrow function, which sets the context its `super` and `new.target`
    /// uses are checked against.
    fn function_body_in(
        &mut self,
        context: FnContext,
        generator: bool,
        is_async: bool,
    ) -> PResult<Vec<Stmt>> {
        let saved = core::mem::replace(&mut self.home, context);
        self.function_depth += 1;
        let body = self.function_body(generator, is_async);
        self.function_depth -= 1;
        self.home = saved;
        body
    }

    /// The parameters of a function, which are inside the function: `arguments` in a default
    /// refers to its own, and `yield` and `await` keep the meaning the function gives them. An
    /// arrow's parameters are not, so `arrow_params` calls `parameters`.
    fn function_parameters(
        &mut self,
        context: FnContext,
        generator: bool,
        is_async: bool,
    ) -> PResult<Params> {
        let saved_home = core::mem::replace(&mut self.home, context);
        let params = self.function_parameters_in(generator, is_async);
        self.home = saved_home;
        params
    }

    fn function_parameters_in(&mut self, generator: bool, is_async: bool) -> PResult<Params> {
        self.function_depth += 1;
        let saved_generator = core::mem::replace(&mut self.in_generator, generator);
        let saved_async = core::mem::replace(&mut self.in_async, is_async);
        let saved_arrow_params = core::mem::replace(&mut self.arrow_params, true);
        let params = self.parameters();
        self.arrow_params = saved_arrow_params;
        self.in_async = saved_async;
        self.in_generator = saved_generator;
        self.function_depth -= 1;
        params
    }

    /// The early errors of a parameter list, checked before the body. The names are distinct when the
    /// list is unique (a method, an accessor, a generator or an async function) or strict, and always
    /// when it is non-simple. A `'use strict'` directive may not follow a non-simple list.
    fn check_parameters(
        &mut self,
        names: &[(Name, Pos)],
        rest: &Option<(Name, Pos)>,
        defaults: &[Option<Expr>],
        has_patterns: bool,
        unique: bool,
    ) -> PResult<()> {
        let simple = rest.is_none() && !has_patterns && defaults.iter().all(Option::is_none);
        let directive = self.at_punct(P::LBrace) && self.starts_with_use_strict(1);
        if directive && !simple {
            return Err(self.syntax(
                "'use strict' is not allowed in a function with a non-simple parameter list",
            ));
        }
        if unique || self.strict || directive || !simple {
            let mut seen = std::collections::HashSet::new();
            for (name, _) in names.iter().chain(rest.iter()) {
                if !seen.insert(&**name) {
                    return Err(self.syntax("duplicate parameter name"));
                }
            }
        }
        if directive && !self.strict {
            // The directive makes the parameters strict code too, retroactively.
            for (name, pos) in names.iter().chain(rest.iter()) {
                self.check_binding_as_strict(name, *pos)?;
            }
        }
        Ok(())
    }

    /// Checks `name` under the strict binding rules, whatever the current strictness.
    fn check_binding_as_strict(&mut self, name: &str, pos: Pos) -> PResult<()> {
        let saved = core::mem::replace(&mut self.strict, true);
        let checked = self.check_strict_binding(name, pos);
        self.strict = saved;
        checked
    }

    /// A getter takes no parameters, and a setter takes exactly one, which is not a rest parameter.
    fn check_accessor(
        &self,
        names: &[(Name, Pos)],
        rest: &Option<(Name, Pos)>,
        setter: bool,
    ) -> PResult<()> {
        let count = names.len() + usize::from(rest.is_some());
        if setter && (count != 1 || rest.is_some()) {
            return Err(self.syntax("a setter takes exactly one parameter"));
        }
        if !setter && count != 0 {
            return Err(self.syntax("a getter takes no parameters"));
        }
        Ok(())
    }

    fn parameters(&mut self) -> PResult<Params> {
        self.expect_punct(P::LParen, "expected '('")?;
        let mut params = Params {
            names: Vec::new(),
            defaults: Vec::new(),
            rest: None,
            patterns: Vec::new(),
        };
        while !self.at_punct(P::RParen) {
            let is_rest = self.eat_punct(P::Ellipsis);
            let destructuring = self.at_punct(P::LBracket) || self.at_punct(P::LBrace);
            let pos = self.pos();
            if destructuring {
                let pattern = self.binding_element()?;
                let (pattern, default) = match pattern {
                    Pattern::Default(target, value) => (*target, Some(*value)),
                    other => (other, None),
                };
                let hidden: Name = Rc::from(format!("%p{}", params.names.len()));
                if is_rest {
                    params.rest = Some((Rc::clone(&hidden), pos));
                } else {
                    params.add((Rc::clone(&hidden), pos), default)?;
                }
                push(&mut params.patterns, (pattern, hidden, pos))?;
            } else if is_rest {
                params.rest = Some(self.identifier()?);
            } else {
                let name = self.identifier()?;
                let default = if self.eat_punct(P::Assign) {
                    Some(self.assignment(true)?)
                } else {
                    None
                };
                params.add(name, default)?;
            }
            if is_rest {
                if !self.at_punct(P::RParen) {
                    return Err(self.syntax("rest parameter must be last"));
                }
                break;
            }
            if !self.eat_punct(P::Comma) {
                break;
            }
        }
        self.expect_punct(P::RParen, "expected ')'")?;
        params.names = exact(params.names);
        params.defaults = exact(params.defaults);
        Ok(params)
    }

    /// A binding pattern, with a default when one follows it.
    fn binding_element(&mut self) -> PResult<Pattern> {
        let target = self.binding_pattern()?;
        if self.eat_punct(P::Assign) {
            let value = self.assignment(true)?;
            return Ok(Pattern::Default(Box::new(target), Box::new(value)));
        }
        Ok(target)
    }

    /// A name, an array pattern, or an object pattern. Object rest is not supported.
    fn binding_pattern(&mut self) -> PResult<Pattern> {
        self.enter()?;
        let pattern = self.binding_pattern_inner();
        self.leave();
        pattern
    }

    fn binding_pattern_inner(&mut self) -> PResult<Pattern> {
        if self.eat_punct(P::LBracket) {
            let mut elements = Vec::new();
            let mut rest = None;
            while !self.at_punct(P::RBracket) {
                if self.eat_punct(P::Comma) {
                    push(&mut elements, None)?;
                    continue;
                }
                if self.eat_punct(P::Ellipsis) {
                    rest = Some(Box::new(self.binding_pattern()?));
                    if !self.at_punct(P::RBracket) {
                        return Err(self.syntax("rest element must be last"));
                    }
                    break;
                }
                push(&mut elements, Some(self.binding_element()?))?;
                if !self.at_punct(P::RBracket) {
                    self.expect_punct(P::Comma, "expected ',' in array pattern")?;
                }
            }
            self.expect_punct(P::RBracket, "expected ']' in array pattern")?;
            return Ok(Pattern::Array(exact(elements), rest));
        }
        if self.eat_punct(P::LBrace) {
            let mut properties = Vec::new();
            let mut rest = None;
            while !self.at_punct(P::RBrace) {
                if self.eat_punct(P::Ellipsis) {
                    let (name, pos) = self.identifier()?;
                    rest = Some(Box::new(Pattern::Name(name, pos)));
                    if !self.at_punct(P::RBrace) {
                        return Err(self.syntax("rest element must be last"));
                    }
                    break;
                }
                let pos = self.pos();
                let shorthand = self.at_identifier_reference();
                let key = self.property_key()?;
                let target = if self.eat_punct(P::Colon) {
                    self.binding_element()?
                } else {
                    let PropKey::Named(name) = &key else {
                        return Err(self.syntax("expected ':' after a computed key"));
                    };
                    if !shorthand {
                        return Err(self.syntax("expected ':' in an object pattern"));
                    }
                    self.check_strict_binding(name, pos)?;
                    let target = Pattern::Name(Rc::clone(name), pos);
                    if self.eat_punct(P::Assign) {
                        let value = self.assignment(true)?;
                        Pattern::Default(Box::new(target), Box::new(value))
                    } else {
                        target
                    }
                };
                push(&mut properties, (key, target))?;
                if !self.at_punct(P::RBrace) {
                    self.expect_punct(P::Comma, "expected ',' in object pattern")?;
                }
            }
            self.expect_punct(P::RBrace, "expected '}' in object pattern")?;
            return Ok(Pattern::Object(exact(properties), rest));
        }
        let (name, pos) = self.identifier()?;
        Ok(Pattern::Name(name, pos))
    }

    fn function(&mut self, expression: bool, is_async: bool) -> PResult<Rc<FunctionNode>> {
        let pos = self.pos();
        // An async function's text starts at `async`, the token just consumed.
        let start = if is_async {
            self.prev_start
        } else {
            self.current().start
        };
        self.advance();
        let generator = self.eat_punct(P::Star);
        // A function expression's name is parsed with the function's own [Yield] and [Await]
        // parameters; a declaration's name keeps the enclosing context's (ECMA-262 15.2, 15.8).
        let saved = (self.in_async, self.in_generator, self.await_reserved);
        if expression {
            self.in_async = is_async;
            self.in_generator = generator;
            self.await_reserved = None;
        }
        let name = match &self.current().tok {
            // `let` is a BindingIdentifier in sloppy code, which `identifier` checks.
            Tok::Ident(_) | Tok::Keyword(Kw::Yield | Kw::Let) | Tok::EscapedWord(_) => {
                self.identifier().map(|(name, _)| Some(name))
            }
            _ if expression || self.default_export => Ok(None),
            _ => Err(self.syntax("expected function name")),
        };
        (self.in_async, self.in_generator, self.await_reserved) = saved;
        let name = name?;
        let Params {
            names,
            defaults,
            rest,
            patterns,
        } = self.function_parameters(FnContext::Ordinary, generator, is_async)?;
        self.check_parameters(
            &names,
            &rest,
            &defaults,
            !patterns.is_empty(),
            generator || is_async,
        )?;
        if let Some(name) = &name {
            // A strict body makes the function's own name strict code (ECMA-262 15.2.1).
            if !self.strict && self.at_punct(P::LBrace) && self.starts_with_use_strict(1) {
                self.check_binding_as_strict(name, pos)?;
            }
        }
        let body = with_parameter_bindings(
            patterns,
            self.function_body_in(FnContext::Ordinary, generator, is_async)?,
        );
        Ok(Rc::new(FunctionNode {
            source: Some(self.span_from(start)),
            is_method: false,
            self_binding: expression && name.is_some(),
            annex_b: Cell::new(false),
            name,
            params: names,
            defaults,
            rest: rest.map(Box::new),
            body: RefCell::new(body),
            is_arrow: false,
            is_generator: generator,
            is_async,
            pos,
        }))
    }

    /// An arrow's ConciseBody: a function body, or an expression that is its return value.
    fn arrow_body(&mut self, is_async: bool, allow_in: bool) -> PResult<Vec<Stmt>> {
        if self.at_punct(P::LBrace) {
            return self.function_body(false, is_async);
        }
        let saved = self.in_function;
        let saved_generator = core::mem::replace(&mut self.in_generator, false);
        let saved_async = core::mem::replace(&mut self.in_async, is_async);
        // An arrow function in a parameter's default value is not part of the parameters itself.
        let saved_arrow_params = core::mem::replace(&mut self.arrow_params, false);
        self.in_function = true;
        let value = self.assignment(allow_in);
        self.in_function = saved;
        self.arrow_params = saved_arrow_params;
        self.in_generator = saved_generator;
        self.in_async = saved_async;
        Ok(vec![Stmt::Return(Some(value?))])
    }

    fn arrow_function(
        &mut self,
        params: Params,
        pos: Pos,
        is_async: bool,
        allow_in: bool,
    ) -> PResult<Expr> {
        if self.at_punct(P::Arrow) && self.current().newline_before {
            return Err(self.syntax("a line terminator may not precede '=>'"));
        }
        self.expect_punct(P::Arrow, "expected '=>'")?;
        // ArrowFormalParameters are always unique, and a strict body constrains them too.
        self.check_parameters(
            &params.names,
            &params.rest,
            &params.defaults,
            !params.patterns.is_empty(),
            true,
        )?;
        // An arrow's parameters keep the enclosing [Await] parameter, but its ConciseBody is
        // parsed with [~Await], so a static block's reservation of `await` ends here.
        let saved_await = self.await_reserved.take();
        let body = self.arrow_body(is_async, allow_in);
        self.await_reserved = saved_await;
        let body = with_parameter_bindings(params.patterns, body?);
        Ok(Expr::Function(Rc::new(FunctionNode {
            source: Some(self.span_from(pos.offset)),
            name: None,
            params: params.names,
            defaults: params.defaults,
            rest: params.rest.map(Box::new),
            body: RefCell::new(body),
            is_arrow: true,
            is_generator: false,
            is_async,
            is_method: false,
            self_binding: false,
            annex_b: Cell::new(false),
            pos,
        })))
    }

    // ---------------------------------------------------------------- expressions

    fn expression(&mut self, allow_in: bool) -> PResult<Expr> {
        let first = self.assignment(allow_in)?;
        if !self.at_punct(P::Comma) {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_punct(P::Comma) {
            push(&mut items, self.assignment(allow_in)?)?;
        }
        Ok(Expr::Sequence(items.into()))
    }

    fn arrow_ahead(&mut self) -> bool {
        self.arrow_head_at(0)
    }

    /// Whether the tokens from `start` are an arrow's parameters followed by `=>`.
    fn arrow_head_at(&mut self, start: usize) -> bool {
        let mut rescanned = None;
        let found = self.arrow_head_tokens(start, &mut rescanned);
        if let Some(index) = rescanned {
            // What follows was read in another mode than the one the parser expects.
            self.drop_ahead(index);
            self.fill(1);
        }
        found
    }

    /// Drops the tokens after the one at `index`, which the lexer then continues from.
    fn drop_ahead(&mut self, index: usize) {
        self.ahead.truncate(index + 1);
        if let Some(token) = self.ahead.get(index) {
            self.lexer.reset_to(token.end);
        }
        self.lex_error = None;
        self.exhausted = false;
    }

    /// Reads the token at `index` again as the start of a regular expression literal or of the
    /// next chunk of a template, so that the lookahead continues after it. Returns whether a
    /// template ends there, or `None` when the text cannot be read so.
    fn rescan_ahead(
        &mut self,
        index: usize,
        template: bool,
        rescanned: &mut Option<usize>,
    ) -> Option<bool> {
        rescanned.get_or_insert(index);
        self.drop_ahead(index);
        if template {
            return self.lexer.scan_tagged_template().ok().map(|chunk| chunk.2);
        }
        let token = self.ahead.get(index)?;
        self.lexer.reset_to(token.start);
        self.lexer.scan_regex().ok().map(|_| true)
    }

    /// Whether a slash after the token at `index` starts a regular expression literal: it does
    /// unless an expression can end there.
    fn regexp_can_follow(&self, index: usize) -> bool {
        match self.peek_tok(index) {
            Tok::Punct(punct) => !matches!(
                punct,
                P::RParen | P::RBracket | P::RBrace | P::PlusPlus | P::MinusMinus
            ),
            Tok::Keyword(keyword) => {
                let operand = matches!(
                    keyword,
                    Kw::This | Kw::Super | Kw::Null | Kw::True | Kw::False
                );
                let property = matches!(
                    self.peek_tok(index - 1),
                    Tok::Punct(P::Dot | P::QuestionDot)
                );
                !operand && !property && !self.keyword_is_identifier(*keyword)
            }
            _ => false,
        }
    }

    /// Follows the token at `index`, whose brackets decide what a slash after them starts.
    fn scan_head_token(&self, index: usize, scan: &mut HeadScan) {
        let mut statement = core::mem::take(&mut scan.statement_start);
        let operand = core::mem::replace(&mut scan.before_operand, self.regexp_can_follow(index));
        let previous = self.peek_tok(index - 1);
        let in_block = matches!(
            scan.levels.last(),
            Some(Level {
                open: Open::Block { .. },
                ..
            })
        );
        let after_dot = matches!(previous, Tok::Punct(P::Dot | P::QuestionDot));
        // A word on a new line, where no operand is missing, starts a statement.
        let is_word = match self.peek_tok(index) {
            Tok::Ident(_) => true,
            Tok::Keyword(keyword) => !matches!(keyword, Kw::In | Kw::Instanceof),
            _ => false,
        };
        let on_new_line = self
            .ahead
            .get(index)
            .is_some_and(|token| token.newline_before);
        if in_block && is_word && !operand && !after_dot && on_new_line {
            statement = true;
            scan.end_item();
        }
        let function = scan.function();
        match self.peek_tok(index) {
            // The operand of an operator, and not a name that can be divided.
            Tok::Ident(name) if &**name == "await" && function.is_async && !after_dot => {
                scan.before_operand = true;
            }
            Tok::Keyword(Kw::Yield) if !after_dot => {
                scan.before_operand = function.is_generator || self.strict;
            }
            // `async` may precede a function declaration.
            Tok::Ident(name) if &**name == "async" => {
                scan.statement_start = statement;
                if let Some(level) = scan.levels.last_mut() {
                    level.method.is_async = true;
                }
            }
            Tok::Punct(P::Star) => {
                if let Some(level) = scan.levels.last_mut() {
                    level.method.is_generator = true;
                }
            }
            Tok::Punct(P::Comma) => scan.end_item(),
            Tok::Punct(P::Assign) => {
                if let Some(level) = scan.levels.last_mut() {
                    level.method = FunctionKind::default();
                }
            }
            Tok::Punct(P::Arrow) => {
                let head = match previous {
                    Tok::Punct(P::RParen) => scan.closed_start,
                    _ => index - 1,
                };
                scan.set_function(FunctionKind {
                    is_async: self.is_async_before(head),
                    is_generator: false,
                });
            }
            Tok::Ident(name) if &**name == "of" && scan.is_in(Open::ControlHead) => {
                scan.before_operand = !operand;
            }
            Tok::Keyword(_) if matches!(previous, Tok::Punct(P::Dot | P::QuestionDot)) => {}
            Tok::Keyword(keyword @ (Kw::Function | Kw::Class)) => scan.bodies.push(PendingBody {
                depth: scan.levels.len(),
                is_class: *keyword == Kw::Class,
                is_declaration: statement,
                function: FunctionKind {
                    is_async: self.is_async_before(index),
                    is_generator: *self.peek_tok(index + 1) == Tok::Punct(P::Star),
                },
            }),
            Tok::Keyword(Kw::Else | Kw::Do | Kw::Try | Kw::Finally) => scan.statement_start = true,
            Tok::Punct(P::Semicolon) => {
                scan.end_item();
                scan.statement_start = in_block;
            }
            Tok::Punct(P::Question) => {
                if let Some(level) = scan.levels.last_mut() {
                    level.ternaries += 1;
                }
            }
            Tok::Punct(P::Colon) => {
                // The end of a label or a `case`, unless it belongs to a conditional expression.
                if let Some(level) = scan.levels.last_mut() {
                    scan.statement_start = in_block && level.ternaries == 0;
                    level.ternaries = level.ternaries.saturating_sub(1);
                    level.method = FunctionKind::default();
                }
            }
            Tok::Punct(P::LParen) => {
                let open = if self.is_control_keyword(index - 1) {
                    Open::ControlHead
                } else {
                    Open::Group
                };
                scan.open(open, index);
            }
            Tok::Punct(P::LBracket) => scan.open(Open::Group, index),
            Tok::Punct(P::LBrace) => {
                let after_head = *previous == Tok::Punct(P::RParen);
                let depth = scan.levels.len();
                let pending = scan.take_body(depth).filter(|body| {
                    // `function` and `class` can also be property names.
                    if body.is_class {
                        !operand || *previous == Tok::Keyword(Kw::Class)
                    } else {
                        after_head
                    }
                });
                // The braces of a method follow its parameters.
                let method = scan
                    .levels
                    .last()
                    .filter(|level| {
                        after_head && matches!(level.open, Open::Object | Open::Class { .. })
                    })
                    .map(|level| level.method);
                let (open, function) = match pending {
                    Some(body) if body.is_class => (
                        Open::Class {
                            is_statement: body.is_declaration,
                        },
                        function,
                    ),
                    Some(body) => (
                        Open::Block {
                            is_statement: body.is_declaration,
                        },
                        body.function,
                    ),
                    // Nothing can divide an arrow function, so only a new statement can start with
                    // a slash after its body.
                    None if *previous == Tok::Punct(P::Arrow) => {
                        // Only this body is in the function, not what follows it.
                        let around = scan
                            .levels
                            .last()
                            .map_or(scan.outer, |level| level.function);
                        scan.set_function(around);
                        (Open::Block { is_statement: true }, function)
                    }
                    None if statement
                        || after_head
                        || !operand
                        || *previous == Tok::Keyword(Kw::Catch) =>
                    {
                        (
                            Open::Block { is_statement: true },
                            method.unwrap_or(function),
                        )
                    }
                    None => (Open::Object, function),
                };
                scan.open_in(open, index, function);
            }
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => scan.close(),
            _ => {}
        }
    }

    /// Whether the word before the token at `index` is `async`.
    fn is_async_before(&self, index: usize) -> bool {
        index > 0
            && matches!(self.peek_tok(index - 1), Tok::Ident(name) if &**name == "async")
            && !(index > 1
                && matches!(
                    self.peek_tok(index - 2),
                    Tok::Punct(P::Dot | P::QuestionDot)
                ))
    }

    /// Whether the token at `index` is a keyword whose parentheses a statement follows.
    fn is_control_keyword(&self, index: usize) -> bool {
        let keyword = match self.peek_tok(index) {
            // `for await (`
            Tok::Ident(name) if &**name == "await" && index > 0 => {
                return *self.peek_tok(index - 1) == Tok::Keyword(Kw::For);
            }
            Tok::Keyword(keyword) => *keyword,
            _ => return false,
        };
        matches!(
            keyword,
            Kw::If | Kw::While | Kw::For | Kw::With | Kw::Switch | Kw::Catch
        ) && !(index > 0
            && matches!(
                self.peek_tok(index - 1),
                Tok::Punct(P::Dot | P::QuestionDot)
            ))
    }

    /// Whether a list of parameters, or its end, can start at the token `index`. This spares most
    /// parenthesized expressions, such as a function that is called at once, a second reading.
    fn parameter_can_start(&mut self, index: usize) -> bool {
        self.fill(index);
        match self.peek_tok(index) {
            Tok::Ident(_) | Tok::EscapedWord(_) => {
                self.fill(index + 1);
                matches!(
                    self.peek_tok(index + 1),
                    Tok::Punct(P::Comma | P::RParen | P::Assign)
                )
            }
            Tok::Keyword(keyword) => self.keyword_is_identifier(*keyword),
            Tok::Punct(punct) => {
                matches!(punct, P::RParen | P::LBracket | P::LBrace | P::Ellipsis)
            }
            _ => false,
        }
    }

    fn arrow_head_tokens(&mut self, start: usize, rescanned: &mut Option<usize>) -> bool {
        self.fill(start + 1);
        match self.peek_tok(start) {
            Tok::Ident(_) | Tok::EscapedWord(_) => {
                *self.peek_tok(start + 1) == Tok::Punct(P::Arrow)
            }
            Tok::Keyword(keyword) if self.keyword_is_identifier(*keyword) => {
                *self.peek_tok(start + 1) == Tok::Punct(P::Arrow)
            }
            Tok::Punct(P::LParen) => {
                if !self.parameter_can_start(start + 1) {
                    return false;
                }
                // The parameter list ends at the parenthesis that closes it, and only an arrow
                // head can be followed by `=>`. The tokens between may be anything balanced.
                let mut offset = start + 1;
                let outer = FunctionKind {
                    is_async: self.await_reserved_here(),
                    is_generator: self.in_generator,
                };
                let mut scan = HeadScan {
                    levels: Vec::new(),
                    outer,
                    outer_current: outer,
                    closed_start: 0,
                    bodies: Vec::new(),
                    before_operand: true,
                    statement_start: false,
                };
                loop {
                    self.fill(offset + 1);
                    let in_template = scan.is_in(Open::Template);
                    match self.peek_tok(offset) {
                        Tok::Eof => return false,
                        Tok::Punct(P::Backtick) => {
                            match self.rescan_ahead(offset, true, rescanned) {
                                Some(true) => scan.before_operand = false,
                                Some(false) => scan.open(Open::Template, offset),
                                None => return false,
                            }
                        }
                        Tok::Punct(P::RBrace) if in_template => {
                            match self.rescan_ahead(offset, true, rescanned) {
                                Some(true) => scan.close(),
                                Some(false) => scan.before_operand = true,
                                None => return false,
                            }
                        }
                        Tok::Punct(P::Slash | P::SlashAssign) if scan.before_operand => {
                            scan.before_operand = false;
                            scan.statement_start = false;
                            if self.rescan_ahead(offset, false, rescanned).is_none() {
                                return false;
                            }
                        }
                        Tok::Punct(P::RParen) if scan.levels.is_empty() => {
                            return *self.peek_tok(offset + 1) == Tok::Punct(P::Arrow);
                        }
                        Tok::Punct(P::RParen | P::RBracket | P::RBrace)
                            if scan.levels.is_empty() =>
                        {
                            return false;
                        }
                        _ => self.scan_head_token(offset, &mut scan),
                    }
                    offset += 1;
                }
            }
            _ => false,
        }
    }

    /// Whether `async` starts an async arrow: an arrow head follows it on the same line.
    fn async_arrow_ahead(&mut self) -> bool {
        if !self.at_word("async") {
            return false;
        }
        self.fill(1);
        !self.ahead.get(1).is_some_and(|token| token.newline_before) && self.arrow_head_at(1)
    }

    /// The parameters of an arrow head: one identifier, or a parenthesised list.
    fn arrow_params(&mut self) -> PResult<Params> {
        if !self.at_punct(P::LParen) {
            let name = self.identifier()?;
            return Ok(Params {
                names: vec![name],
                defaults: Vec::new(),
                rest: None,
                patterns: Vec::new(),
            });
        }
        let saved = core::mem::replace(&mut self.arrow_params, true);
        let params = self.parameters();
        self.arrow_params = saved;
        params
    }

    /// A yield expression, or `yield*`, which may not have a line break before its `*`.
    fn yield_expression(&mut self, allow_in: bool) -> PResult<Expr> {
        self.advance();
        if self.at_punct(P::Star) && !self.current().newline_before {
            self.advance();
            let operand = self.assignment(allow_in)?;
            return Ok(Expr::YieldStar(Box::new(operand)));
        }
        let ends = self.current().newline_before
            || matches!(
                self.current().tok,
                Tok::Eof
                    | Tok::Punct(
                        P::RParen | P::RBracket | P::RBrace | P::Comma | P::Semicolon | P::Colon
                    )
            );
        if ends {
            return Ok(Expr::Yield(None));
        }
        let value = self.assignment(allow_in)?;
        Ok(Expr::Yield(Some(Box::new(value))))
    }

    fn assignment(&mut self, allow_in: bool) -> PResult<Expr> {
        self.enter()?;
        let result = self.assignment_inner(allow_in);
        self.leave();
        result
    }

    fn assignment_inner(&mut self, allow_in: bool) -> PResult<Expr> {
        if self.in_generator
            && !self.arrow_params
            && matches!(self.current().tok, Tok::Keyword(Kw::Yield))
        {
            return self.yield_expression(allow_in);
        }
        if self.arrow_ahead() {
            let pos = self.pos();
            let params = self.arrow_params()?;
            return self.arrow_function(params, pos, false, allow_in);
        }
        if self.async_arrow_ahead() {
            let pos = self.pos();
            self.advance();
            let saved_async = core::mem::replace(&mut self.in_async, true);
            let params = self.arrow_params();
            self.in_async = saved_async;
            return self.arrow_function(params?, pos, true, allow_in);
        }
        let cover_mark = self.cover_errors.len();
        let target_start = self.current().start;
        let mut target = self.conditional(allow_in)?;
        let parenthesized = self.last_parenthesized == (target_start, self.current().start);
        if let Tok::Punct(punct) = self.current().tok {
            let logical = match punct {
                P::AmpAmpAssign => Some(LogicOp::And),
                P::PipePipeAssign => Some(LogicOp::Or),
                P::QuestionQuestionAssign => Some(LogicOp::Nullish),
                _ => None,
            };
            if let Some(op) = logical {
                self.check_strict_target(&target)?;
                if !is_assignment_target(&target) {
                    return Err(self.syntax("invalid assignment target"));
                }
                self.advance();
                let value = unnamed_if(parenthesized, self.assignment(allow_in)?);
                return Ok(Expr::LogicalAssign {
                    op,
                    target: Box::new(target),
                    value: Box::new(value),
                });
            }
            if let Some(op) = assignment_operator(punct) {
                if parenthesized && matches!(target, Expr::Array(..) | Expr::Object(..)) {
                    return Err(self.syntax("invalid assignment target"));
                }
                if op.is_none() && matches!(target, Expr::Array(..) | Expr::Object(..)) {
                    self.check_patternable(target_start)?;
                    let pattern = self.assignment_pattern(&mut target)?;
                    self.cover_errors.truncate(cover_mark);
                    self.advance();
                    let value = self.assignment(allow_in)?;
                    return Ok(Expr::DestructuringAssign {
                        pattern: Box::new(pattern),
                        value: Box::new(value),
                    });
                }
                self.check_strict_target(&target)?;
                if !self.is_simple_target(&target) {
                    return Err(self.syntax("invalid assignment target"));
                }
                self.advance();
                let value = unnamed_if(parenthesized, self.assignment(allow_in)?);
                return Ok(Expr::Assign {
                    op,
                    target: Box::new(target),
                    value: Box::new(value),
                });
            }
        }
        Ok(target)
    }

    /// Reinterprets an array or object literal on the left of `=` as an assignment pattern. Its
    /// leaves are identifiers, members and indices, with defaults and rest elements. The literal's
    /// parts are taken out of `target`, which is left as `Null`.
    /// Whether an element or property value that started at `start` keeps the enclosing literal
    /// from becoming a pattern: a parenthesized literal or assignment, or a literal that cannot
    /// itself become one. A parenthesized simple target such as `(a)` or `(a.b)` is allowed.
    fn blocks_pattern(&self, start: u32, element: &Expr) -> bool {
        let parenthesized = self.last_parenthesized == (start, self.current().start);
        match element {
            Expr::Array(..) | Expr::Object(..) => {
                parenthesized || self.unpatternable.contains(&start)
            }
            Expr::Assign { .. } | Expr::DestructuringAssign { .. } | Expr::LogicalAssign { .. } => {
                parenthesized
            }
            _ => false,
        }
    }

    /// Fails when the literal that started at `start` cannot become an assignment pattern.
    fn check_patternable(&self, start: u32) -> PResult<()> {
        if self.unpatternable.contains(&start) {
            return Err(self.syntax("invalid destructuring assignment target"));
        }
        Ok(())
    }

    fn assignment_pattern(&self, target: &mut Expr) -> PResult<Pattern> {
        match target {
            Expr::Ident(name, pos) => {
                self.check_strict_binding(name, *pos)?;
                Ok(Pattern::Name(Rc::clone(name), *pos))
            }
            Expr::Member(..)
            | Expr::Index(..)
            | Expr::PrivateMember(..)
            | Expr::SuperMember(..) => Ok(Pattern::Target(Box::new(take_expr(target)))),
            Expr::Assign {
                op: None,
                target: inner,
                value,
            } => {
                let pattern = self.assignment_pattern(inner)?;
                Ok(Pattern::Default(
                    Box::new(pattern),
                    Box::new(take_expr(value)),
                ))
            }
            // A nested `[..] = v` or `{..} = v` was already read as a destructuring assignment:
            // as an element it is a pattern with a default.
            Expr::DestructuringAssign { pattern, value } => {
                let pattern = core::mem::replace(&mut **pattern, Pattern::Array(Vec::new(), None));
                Ok(Pattern::Default(
                    Box::new(pattern),
                    Box::new(take_expr(value)),
                ))
            }
            Expr::Array(items, trailing_comma) => {
                if *trailing_comma {
                    return Err(self.syntax("a rest element cannot be followed by a comma"));
                }
                let mut elements = Vec::new();
                let mut rest = None;
                let count = items.len();
                for (index, item) in items.iter_mut().enumerate() {
                    match item {
                        Expr::Hole => push(&mut elements, None)?,
                        Expr::Spread(inner) if index + 1 == count => {
                            rest = Some(Box::new(self.rest_pattern(inner, false)?));
                        }
                        Expr::Spread(_) => return Err(self.syntax("rest element must be last")),
                        item => push(&mut elements, Some(self.assignment_pattern(item)?))?,
                    }
                }
                Ok(Pattern::Array(elements, rest))
            }
            Expr::Object(properties, trailing_comma) => {
                if *trailing_comma {
                    return Err(self.syntax("a rest element cannot be followed by a comma"));
                }
                let mut pattern_properties = Vec::new();
                let mut rest = None;
                let count = properties.len();
                for (index, (key, value)) in properties.iter_mut().enumerate() {
                    let key = core::mem::replace(key, PropKey::Spread);
                    match key {
                        PropKey::Spread if index + 1 == count => {
                            rest = Some(Box::new(self.rest_pattern(value, true)?));
                        }
                        PropKey::Spread => return Err(self.syntax("rest element must be last")),
                        key => push(
                            &mut pattern_properties,
                            (key, self.assignment_pattern(value)?),
                        )?,
                    }
                }
                Ok(Pattern::Object(pattern_properties, rest))
            }
            _ => Err(self.syntax("invalid destructuring assignment target")),
        }
    }

    /// The target of a rest element. It takes no initializer, and an object rest element takes a
    /// simple target rather than a nested pattern.
    fn rest_pattern(&self, target: &mut Expr, object: bool) -> PResult<Pattern> {
        match self.assignment_pattern(target)? {
            Pattern::Default(..) => Err(self.syntax("a rest element cannot have an initializer")),
            Pattern::Array(..) | Pattern::Object(..) if object => {
                Err(self.syntax("an object rest element must be a simple target"))
            }
            pattern => Ok(pattern),
        }
    }

    fn conditional(&mut self, allow_in: bool) -> PResult<Expr> {
        let test = self.logical_or(allow_in)?;
        if !self.eat_punct(P::Question) {
            return Ok(test);
        }
        let consequent = self.assignment(true)?;
        self.expect_punct(P::Colon, "expected ':'")?;
        let alternate = self.assignment(allow_in)?;
        Ok(Expr::Conditional(Box::new((test, consequent, alternate))))
    }

    fn logical_or(&mut self, allow_in: bool) -> PResult<Expr> {
        let (mut left, mut has_unparenthesized_and) = self.logical_and(allow_in)?;
        let mut saw_or = false;
        let mut saw_nullish = false;
        loop {
            let op = if self.at_punct(P::PipePipe) {
                LogicOp::Or
            } else if self.at_punct(P::QuestionQuestion) {
                LogicOp::Nullish
            } else {
                return Ok(left);
            };
            // The ECMAScript grammar disallows mixing ?? with && or || without
            // parentheses. A grouped expression has already been reduced to a
            // primary by this point, so its operators do not set these flags.
            if (op == LogicOp::Nullish && (saw_or || has_unparenthesized_and))
                || (op == LogicOp::Or && saw_nullish)
            {
                return Err(self.syntax("nullish coalescing cannot be mixed with && or ||"));
            }
            self.advance();
            self.enter()?;
            let right = self.logical_and(allow_in);
            self.leave();
            let (right, right_has_and) = right?;
            if op == LogicOp::Nullish && right_has_and {
                return Err(self.syntax("nullish coalescing cannot be mixed with && or ||"));
            }
            has_unparenthesized_and |= right_has_and;
            saw_or |= op == LogicOp::Or;
            saw_nullish |= op == LogicOp::Nullish;
            left = Expr::Logical(op, Box::new(left), Box::new(right));
        }
    }

    /// Returns whether this logical-AND production contains an ungrouped `&&`.
    fn logical_and(&mut self, allow_in: bool) -> PResult<(Expr, bool)> {
        let mut left = self.binary(0, allow_in)?;
        let mut has_and = false;
        while self.eat_punct(P::AmpAmp) {
            has_and = true;
            self.enter()?;
            let right = self.binary(0, allow_in);
            self.leave();
            left = Expr::Logical(LogicOp::And, Box::new(left), Box::new(right?));
        }
        Ok((left, has_and))
    }

    fn binary(&mut self, min_precedence: u8, allow_in: bool) -> PResult<Expr> {
        let mut left = self.unary()?;
        while let Some((precedence, op)) = binary_precedence(&self.current().tok, allow_in) {
            if precedence <= min_precedence {
                break;
            }
            self.advance();
            // `**` is right-associative; everything else is left-associative.
            let next_min = if op == BinOp::Exp {
                precedence - 1
            } else {
                precedence
            };
            self.enter()?;
            let right = self.binary(next_min, allow_in);
            self.leave();
            left = Expr::Binary(op, Box::new(left), Box::new(right?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult<Expr> {
        self.enter()?;
        let result = self.unary_inner();
        self.leave();
        result
    }

    fn unary_inner(&mut self) -> PResult<Expr> {
        if self.in_async
            && !self.current().escaped
            && matches!(&self.current().tok, Tok::Ident(name) if &**name == "await")
        {
            if self.arrow_params {
                return Err(self.syntax("'await' is not allowed in async function parameters"));
            }
            self.advance();
            if !self.in_function {
                self.module_await = true;
            }
            let operand = self.unary()?;
            // An await expression is a unary expression, so it cannot be the base of `**`.
            if self.at_punct(P::StarStar) {
                return Err(self.syntax("unary operand of '**' must be parenthesized"));
            }
            return Ok(Expr::Await(Box::new(operand)));
        }
        let op = match self.current().tok {
            Tok::Punct(P::Minus) => Some(UnaryOp::Neg),
            Tok::Punct(P::Plus) => Some(UnaryOp::Plus),
            Tok::Punct(P::Bang) => Some(UnaryOp::Not),
            Tok::Punct(P::Tilde) => Some(UnaryOp::BitNot),
            Tok::Keyword(Kw::Typeof) => Some(UnaryOp::TypeOf),
            Tok::Keyword(Kw::Void) => Some(UnaryOp::Void),
            Tok::Keyword(Kw::Delete) => Some(UnaryOp::Delete),
            Tok::Punct(P::PlusPlus | P::MinusMinus) => {
                let increment = self.at_punct(P::PlusPlus);
                self.advance();
                let target = self.unary()?;
                self.check_strict_target(&target)?;
                if !self.is_simple_target(&target) {
                    return Err(self.invalid_target(&target, "invalid update target"));
                }
                return Ok(Expr::Update {
                    increment,
                    prefix: true,
                    target: Box::new(target),
                });
            }
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let operand = self.unary()?;
            if op == UnaryOp::Delete && is_private_reference(&operand) {
                return Err(self.syntax("a private field may not be deleted"));
            }
            if op == UnaryOp::Delete && self.strict && matches!(operand, Expr::Ident(..)) {
                return Err(self.syntax("an identifier may not be deleted in strict code"));
            }
            if self.at_punct(P::StarStar) {
                return Err(self.syntax("unary operand of '**' must be parenthesized"));
            }
            return Ok(Expr::Unary(op, Box::new(operand)));
        }
        let expr = self.call_member()?;
        if (self.at_punct(P::PlusPlus) || self.at_punct(P::MinusMinus))
            && !self.current().newline_before
        {
            self.check_strict_target(&expr)?;
            if !self.is_simple_target(&expr) {
                return Err(self.invalid_target(&expr, "invalid update target"));
            }
            let increment = self.at_punct(P::PlusPlus);
            self.advance();
            return Ok(Expr::Update {
                increment,
                prefix: false,
                target: Box::new(expr),
            });
        }
        Ok(expr)
    }

    fn arguments(&mut self) -> PResult<Vec<Expr>> {
        self.expect_punct(P::LParen, "expected '('")?;
        let mut args = Vec::new();
        while !self.at_punct(P::RParen) {
            if self.eat_punct(P::Ellipsis) {
                let spread = Expr::Spread(Box::new(self.assignment(true)?));
                add(&mut args, spread)?;
            } else {
                let argument = self.assignment(true)?;
                add(&mut args, argument)?;
            }
            if !self.eat_punct(P::Comma) {
                break;
            }
        }
        self.expect_punct(P::RParen, "expected ')'")?;
        Ok(exact(args))
    }

    fn call_member(&mut self) -> PResult<Expr> {
        self.call_member_chain()
    }

    /// A call or member chain. An optional link (`?.`) makes the chain a short circuit boundary.
    fn call_member_chain(&mut self) -> PResult<Expr> {
        // Where the callee of a call is: its last name, or its start.
        let mut pos = self.pos();
        let mut expr = if self.at_kw(Kw::New) {
            self.enter()?;
            let expr = self.new_expression();
            self.leave();
            expr?
        } else if self.at_kw(Kw::Import) {
            self.import_call()?
        } else {
            self.primary()?
        };
        let mut optional = false;
        loop {
            match self.current().tok {
                Tok::Punct(P::Dot) => {
                    self.advance();
                    pos = self.pos();
                    if self.at_punct(P::Hash) {
                        let name = self.private_reference()?;
                        expr = Expr::PrivateMember(Box::new((expr, name)));
                    } else {
                        let name = self.property_name()?;
                        expr = Expr::Member(Box::new((expr, name)));
                    }
                }
                Tok::Punct(P::LBracket) => {
                    pos = self.pos();
                    self.advance();
                    let index = self.expression(true)?;
                    self.expect_punct(P::RBracket, "expected ']'")?;
                    expr = Expr::Index(Box::new(expr), Box::new(index));
                }
                Tok::Punct(P::LParen) => {
                    let args = self.arguments()?;
                    let eval = self.eval_context(&expr);
                    expr = Expr::Call(Box::new(CallExpr {
                        callee: expr,
                        args,
                        pos,
                        eval,
                    }));
                }
                Tok::Punct(P::QuestionDot) => {
                    optional = true;
                    self.advance();
                    if !self.at_punct(P::LParen) {
                        pos = self.pos();
                    }
                    expr = match self.current().tok {
                        Tok::Punct(P::LParen) => {
                            let args = self.arguments()?;
                            Expr::OptCall(Box::new(CallExpr {
                                callee: expr,
                                args,
                                pos,
                                eval: None,
                            }))
                        }
                        Tok::Punct(P::LBracket) => {
                            self.advance();
                            let index = self.expression(true)?;
                            self.expect_punct(P::RBracket, "expected ']'")?;
                            Expr::OptIndex(Box::new(expr), Box::new(index))
                        }
                        Tok::Punct(P::Hash) => {
                            let name = self.private_reference()?;
                            Expr::OptPrivateMember(Box::new((expr, name)))
                        }
                        _ => {
                            let name = self.property_name()?;
                            Expr::OptMember(Box::new((expr, name)))
                        }
                    };
                }
                Tok::Punct(P::Backtick) => {
                    if optional {
                        return Err(self.syntax("tagged template in an optional chain"));
                    }
                    expr = self.tagged_template(expr, pos)?;
                }
                _ => {
                    return Ok(if optional {
                        Expr::Chain(Box::new(expr))
                    } else {
                        expr
                    });
                }
            }
        }
    }

    /// `#name` after `.` or `?.`, which must name a private member of an enclosing class.
    fn private_reference(&mut self) -> PResult<Name> {
        let hash = self.pos();
        let hash_start = self.current().start;
        self.advance();
        if self.current().start != hash_start + 1 {
            return Err(self.syntax("whitespace is not allowed after '#' in a private name"));
        }
        let name: Name = Rc::from(format!("#{}", self.property_name()?));
        self.note_private_reference(&name, hash)?;
        Ok(name)
    }

    /// `import(specifier)` or `import(specifier, options)`, an ImportCall (ECMA-262 13.3.10).
    /// Its early errors are checked, but dynamic import is not supported: a script that has
    /// no early error is reported unsupported. In a Script, `import.meta` is a SyntaxError.
    fn import_call(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let mut callee = "%import";
        if *self.peek_tok(1) == Tok::Punct(P::Dot) {
            self.advance();
            self.advance();
            if self.at_word("meta") {
                if !self.module {
                    return Err(self.syntax("'import.meta' is only valid in modules"));
                }
                self.advance();
                return Ok(Expr::Ident(Rc::from(crate::ast::IMPORT_META), pos));
            }
            callee = if self.at_word("source") {
                crate::ast::IMPORT_SOURCE
            } else if self.at_word("defer") {
                crate::ast::IMPORT_DEFER
            } else {
                return Err(self.syntax("expected 'meta', 'source' or 'defer' after 'import.'"));
            };
            if *self.peek_tok(1) != Tok::Punct(P::LParen) {
                return Err(self.syntax("a phased import must be called"));
            }
        } else if *self.peek_tok(1) != Tok::Punct(P::LParen) {
            return Err(self.syntax("'import' is only valid as a call in scripts"));
        }
        self.advance();
        self.advance();
        let mut args = Vec::new();
        while !self.at_punct(P::RParen) && args.len() < 2 {
            push(&mut args, self.assignment(true)?)?;
            if !self.eat_punct(P::Comma) {
                break;
            }
        }
        if args.is_empty() {
            return Err(self.syntax("'import()' needs a specifier"));
        }
        self.expect_punct(P::RParen, "expected ')'")?;
        Ok(Expr::Call(Box::new(CallExpr {
            callee: Expr::Ident(Rc::from(callee), pos),
            args,
            pos,
            eval: None,
        })))
    }

    /// The context of the eval code of a call of `callee`, when it is the identifier `eval`.
    fn eval_context(&self, callee: &Expr) -> Option<EvalContext> {
        if !matches!(callee, Expr::Ident(name, _) if &**name == "eval") {
            return None;
        }
        let (new_target, super_property, super_call) = match self.home {
            FnContext::TopLevel => (false, false, false),
            FnContext::Ordinary => (true, false, false),
            FnContext::ObjectMethod | FnContext::Method => (true, true, false),
            FnContext::DerivedConstructor => (true, true, true),
        };
        Some(EvalContext {
            new_target,
            super_property,
            super_call,
            no_arguments: self.arguments_forbidden == Some(self.function_depth),
        })
    }

    /// `new.target`, or `new callee` with its optional arguments.
    fn new_expression(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.advance();
        if self.eat_punct(P::Dot) {
            let escaped = self.current().escaped;
            let name = self.property_name()?;
            if &*name != "target" || escaped {
                return Err(self.syntax("expected 'new.target'"));
            }
            if self.home == FnContext::TopLevel {
                return Err(self.syntax("'new.target' is only valid in a function"));
            }
            return Ok(Expr::NewTarget(pos));
        }
        let pos = self.pos();
        let callee = self.member_only()?;
        let args = if self.at_punct(P::LParen) {
            self.arguments()?
        } else if self.at_punct(P::QuestionDot) {
            // Only a MemberExpression may start an optional chain, and `new` without arguments
            // is not one (ECMA-262 13.3).
            return Err(self.syntax("'new' cannot be used with an optional chain"));
        } else {
            Vec::new()
        };
        Ok(Expr::New(Box::new(CallExpr {
            callee,
            args,
            pos,
            eval: None,
        })))
    }

    /// Member expression without call suffixes, used for `new` callees.
    fn member_only(&mut self) -> PResult<Expr> {
        let mut expr = if self.at_kw(Kw::New) {
            self.enter()?;
            let expr = self.new_expression();
            self.leave();
            expr?
        } else {
            self.primary()?
        };
        loop {
            match self.current().tok {
                Tok::Punct(P::Dot) => {
                    self.advance();
                    if self.at_punct(P::Hash) {
                        let name = self.private_reference()?;
                        expr = Expr::PrivateMember(Box::new((expr, name)));
                    } else {
                        let name = self.property_name()?;
                        expr = Expr::Member(Box::new((expr, name)));
                    }
                }
                Tok::Punct(P::LBracket) => {
                    self.advance();
                    let index = self.expression(true)?;
                    self.expect_punct(P::RBracket, "expected ']'")?;
                    expr = Expr::Index(Box::new(expr), Box::new(index));
                }
                // `new tag`x`` constructs the result of the tagged template (ECMA-262 13.3
                // MemberExpression : MemberExpression TemplateLiteral).
                Tok::Punct(P::Backtick) => {
                    let pos = self.pos();
                    expr = self.tagged_template(expr, pos)?;
                }
                _ => return Ok(expr),
            }
        }
    }

    /// The error for a target that cannot be assigned, updated or iterated into. A `super`
    /// property is a valid target, which is not supported yet.
    fn invalid_target(&self, _target: &Expr, message: &'static str) -> SourceError {
        self.syntax(message)
    }

    /// `super(...)`, `super.name` or `super[key]`, which the function context must allow.
    fn super_reference(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.advance();
        if self.at_punct(P::LParen) {
            if self.home != FnContext::DerivedConstructor {
                return Err(self.syntax("'super()' is only valid in a derived class constructor"));
            }
            let args = self.arguments()?;
            return Ok(Expr::SuperCall(Box::new(SuperCall { args, pos })));
        }
        match self.home {
            FnContext::TopLevel | FnContext::Ordinary => {
                return Err(self.syntax("'super' is only valid in a method"));
            }
            FnContext::Method | FnContext::ObjectMethod | FnContext::DerivedConstructor => {}
        }
        if self.eat_punct(P::Dot) {
            let name = self.property_name()?;
            let key = Expr::Str(name.encode_utf16().collect::<Vec<u16>>().into(), false);
            return Ok(Expr::SuperMember(Box::new(key), pos));
        }
        if self.eat_punct(P::LBracket) {
            let key = self.expression(true)?;
            self.expect_punct(P::RBracket, "expected ']'")?;
            return Ok(Expr::SuperMember(Box::new(key), pos));
        }
        Err(self.syntax("'super' must be followed by an argument list or a member"))
    }

    fn primary(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let tok = self.current().tok.clone();
        match tok {
            Tok::Number(value) => {
                let legacy = self.current().legacy;
                self.advance();
                Ok(sloppy_if(legacy, Expr::Number(value)))
            }
            Tok::BigInt(digits) => {
                self.advance();
                Ok(Expr::BigInt(digits))
            }
            Tok::Str(units) => {
                let legacy = self.current().legacy;
                let raw_strict = self
                    .lexer
                    .is_unescaped_use_strict_literal(self.current().start);
                self.advance();
                Ok(sloppy_if(legacy, Expr::Str(units, raw_strict)))
            }
            Tok::Punct(P::Hash) => {
                // `#name` is only valid before `in`, which the binary operator checks.
                self.advance();
                let name: Name = Rc::from(format!("#{}", self.property_name()?));
                self.note_private_reference(&name, pos)?;
                Ok(Expr::PrivateName(name))
            }
            Tok::Ident(name) => {
                let escaped = self.current().escaped;
                self.advance();
                // An escaped `await` reaches here in async code, where it is reserved.
                if &*name == "await" && self.await_reserved_here() {
                    return Err(self.syntax("'await' is not a valid identifier here"));
                }
                if (self.strict && Self::is_strict_reserved(&name)) || &*name == "enum" {
                    return Err(self.syntax(
                        "a reserved word may not be used as an identifier in strict code",
                    ));
                }
                if &*name == "async"
                    && !escaped
                    && matches!(self.current().tok, Tok::Keyword(Kw::Function))
                    && !self.current().newline_before
                {
                    return Ok(Expr::Function(self.function(true, true)?));
                }
                if &*name == "arguments" && self.arguments_forbidden == Some(self.function_depth) {
                    return Err(self.syntax(
                        "'arguments' is not allowed in a class field initializer or static block",
                    ));
                }
                Ok(Expr::Ident(name, pos))
            }
            Tok::Keyword(Kw::True) => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            Tok::Keyword(Kw::False) => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            Tok::Keyword(Kw::Yield) if !self.in_generator && !self.strict => {
                self.advance();
                Ok(Expr::Ident(Rc::from("yield"), pos))
            }
            Tok::Keyword(Kw::Let) if !self.strict => {
                self.advance();
                Ok(Expr::Ident(Rc::from("let"), pos))
            }
            Tok::EscapedWord(_) if self.escaped_identifier().is_some() => {
                let name = self
                    .escaped_identifier()
                    .ok_or_else(|| self.syntax("expected identifier"))?;
                self.advance();
                Ok(Expr::Ident(name, pos))
            }
            Tok::Keyword(Kw::Null) => {
                self.advance();
                Ok(Expr::Null(pos))
            }
            Tok::Keyword(Kw::This) => {
                self.advance();
                Ok(Expr::This(pos))
            }
            Tok::Keyword(Kw::Function) => Ok(Expr::Function(self.function(true, false)?)),
            Tok::Keyword(Kw::Class) => self.class_expression(),
            Tok::Punct(P::At) => {
                self.class_decorators()?;
                self.class_expression()
            }
            Tok::Keyword(Kw::Super) => self.super_reference(),
            // An ImportCall is not a MemberExpression, so `new import(x)` is a SyntaxError, but
            // `import.meta` is one.
            Tok::Keyword(Kw::Import) => {
                self.fill(2);
                let meta = *self.peek_tok(1) == Tok::Punct(P::Dot)
                    && matches!(self.peek_tok(2), Tok::Ident(word) if &**word == "meta");
                if meta {
                    return self.import_call();
                }
                Err(self.syntax("'import' is only valid as a call in scripts"))
            }
            Tok::Punct(P::LParen) => {
                let open = self.current().start;
                self.advance();
                let expr = self.expression(true)?;
                self.expect_punct(P::RParen, "expected ')'")?;
                self.last_parenthesized = (open, self.current().start);
                Ok(expr)
            }
            Tok::Punct(P::LBracket | P::LBrace) => {
                let cover_mark = self.cover_errors.len();
                let literal = if self.at_punct(P::LBracket) {
                    self.array_literal()?
                } else {
                    self.object_literal()?
                };
                // A literal that is the base of a member access or call is not a pattern, so a
                // CoverInitializedName in it is an error even inside an enclosing pattern.
                let base = matches!(
                    self.current().tok,
                    Tok::Punct(P::Dot | P::LBracket | P::LParen | P::QuestionDot | P::Backtick)
                );
                if base && self.cover_errors.len() > cover_mark {
                    return Err(self.cover_errors.swap_remove(cover_mark));
                }
                Ok(literal)
            }
            Tok::Punct(P::Slash | P::SlashAssign) => self.regexp_literal(),
            Tok::Punct(P::Backtick) => self.template_literal(),
            _ => Err(self.syntax("unexpected token")),
        }
    }

    fn array_literal(&mut self) -> PResult<Expr> {
        let literal_start = self.current().start;
        self.advance();
        let mut unpatternable = false;
        let mut items = Vec::new();
        // Set when the last element is a rest element followed by a comma.
        let mut comma_after_rest = false;
        while !self.at_punct(P::RBracket) {
            comma_after_rest = false;
            // A comma where an element belongs is an elision, which leaves a hole.
            if self.eat_punct(P::Comma) {
                push(&mut items, Expr::Hole)?;
                continue;
            }
            let rest = self.eat_punct(P::Ellipsis);
            let start = self.current().start;
            let item = self.assignment(true)?;
            unpatternable |= self.blocks_pattern(start, &item);
            if rest {
                push(&mut items, Expr::Spread(Box::new(item)))?;
            } else {
                push(&mut items, item)?;
            }
            if !self.eat_punct(P::Comma) {
                break;
            }
            comma_after_rest = rest;
        }
        self.expect_punct(P::RBracket, "expected ']'")?;
        if unpatternable {
            self.unpatternable.push(literal_start);
        }
        Ok(Expr::Array(items.into(), comma_after_rest))
    }

    /// A property name: an identifier or keyword, a string, a number, or `[expression]`.
    fn property_key(&mut self) -> PResult<PropKey> {
        Ok(match self.current().tok.clone() {
            Tok::Punct(P::LBracket) => {
                self.advance();
                let key = self.assignment(true)?;
                self.expect_punct(P::RBracket, "expected ']'")?;
                PropKey::Computed(key)
            }
            Tok::Str(units) => {
                self.advance();
                match String::from_utf16(&units) {
                    Ok(name) => PropKey::Named(Rc::from(name)),
                    // JS property names are UTF-16 sequences, not necessarily
                    // valid Unicode scalar strings. Preserve lone surrogates
                    // through the existing computed-string key path.
                    Err(_) => PropKey::Computed(Expr::Str(units, false)),
                }
            }
            Tok::BigInt(digits) => {
                self.advance();
                if digits.starts_with("0x") || digits.starts_with("0o") || digits.starts_with("0b")
                {
                    PropKey::Computed(Expr::BigInt(digits))
                } else {
                    PropKey::Named(Rc::from(&*digits))
                }
            }
            Tok::Number(value) => {
                self.advance();
                PropKey::Named(Rc::from(number_to_string(value)))
            }
            _ => PropKey::Named(self.property_name()?),
        })
    }

    /// In strict code, `eval` and `arguments` may not be bound or assigned.
    /// The names that strict code reserves: an identifier with one of them may not be bound or used.
    fn is_strict_reserved(name: &str) -> bool {
        matches!(
            name,
            "implements"
                | "interface"
                | "let"
                | "package"
                | "private"
                | "protected"
                | "public"
                | "static"
                | "yield"
        )
    }

    fn check_strict_binding(&self, name: &str, pos: Pos) -> PResult<()> {
        if name == crate::ast::IMPORT_META {
            return Err(SourceError::at(
                SourceErrorKind::Syntax,
                "'import.meta' is not a valid assignment target",
                pos.offset,
            ));
        }
        if name == "await" && self.await_reserved_here() {
            return Err(SourceError::at(
                SourceErrorKind::Syntax,
                "'await' is not a valid identifier here",
                pos.offset,
            ));
        }
        if name == "enum" {
            return Err(SourceError::at(
                SourceErrorKind::Syntax,
                "'enum' is a reserved word",
                pos.offset,
            ));
        }
        if self.strict && Self::is_strict_reserved(name) {
            return Err(SourceError::at(
                SourceErrorKind::Syntax,
                "a reserved word may not be a binding name in strict code",
                pos.offset,
            ));
        }
        if self.strict && (name == "eval" || name == "arguments") {
            return Err(SourceError::at(
                SourceErrorKind::Syntax,
                "'eval' and 'arguments' may not be bound or assigned in strict code",
                pos.offset,
            ));
        }
        Ok(())
    }

    /// The target of an assignment or update, which strict code may not make `eval` or `arguments`.
    fn check_strict_target(&self, target: &Expr) -> PResult<()> {
        match target {
            Expr::Ident(name, pos) => self.check_strict_binding(name, *pos),
            _ => Ok(()),
        }
    }

    /// The name of a class. A class is strict code, so `yield` is no name for one.
    fn class_name(&mut self) -> PResult<Name> {
        if self.at_kw(Kw::Yield) {
            return Err(self.syntax("'yield' is not a valid class name"));
        }
        // A class name is strict code even inside sloppy code.
        let saved = core::mem::replace(&mut self.strict, true);
        let parsed = self
            .identifier()
            .and_then(|(name, pos)| self.check_strict_binding(&name, pos).map(|()| name));
        self.strict = saved;
        parsed
    }

    /// A class declaration, which binds its name with `let`.
    fn class_declaration(&mut self) -> PResult<Stmt> {
        self.advance();
        let start = self.prev_start;
        let pos = self.pos();
        let name = self.class_name()?;
        let class = self.class_tail(Some(Rc::clone(&name)), start)?;
        let end = self.pos().offset;
        Ok(Stmt::Decl(
            DeclKind::Let,
            vec![Declarator {
                target: Binding::Name(name),
                init: Some(Expr::Class(Box::new(class))),
                pos,
                end,
                dispose: Dispose::None,
            }],
        ))
    }

    /// The decorators before `class`, which the class's `class_tail` takes. Only one list may
    /// precede a class.
    pub(crate) fn class_decorators(&mut self) -> PResult<()> {
        if !self.pending_decorators.is_empty() {
            return Err(self.syntax("a class may have only one decorator list"));
        }
        let decorators = self.decorator_list()?;
        if !self.at_kw(Kw::Class) {
            return Err(self.syntax("decorators must precede a class"));
        }
        self.pending_decorators = decorators;
        Ok(())
    }

    /// A DecoratorList: each `@` then a DecoratorMemberExpression (an identifier reference and
    /// `.name` or `.#name` steps), that followed by arguments, or a parenthesized expression.
    pub(crate) fn decorator_list(&mut self) -> PResult<Vec<Expr>> {
        let mut decorators = Vec::new();
        while self.at_punct(P::At) {
            let pos = self.pos();
            self.advance();
            if self.eat_punct(P::LParen) {
                let expr = self.expression(true)?;
                self.expect_punct(P::RParen, "expected ')'")?;
                push(&mut decorators, expr)?;
                continue;
            }
            if !matches!(self.current().tok, Tok::Ident(_) | Tok::Keyword(Kw::Yield)) {
                return Err(self.syntax("expected a decorator"));
            }
            let mut expr = self.primary()?;
            if !matches!(expr, Expr::Ident(..)) {
                return Err(self.syntax("expected a decorator"));
            }
            while self.eat_punct(P::Dot) {
                if self.at_punct(P::Hash) {
                    let at = self.pos();
                    let hash_start = self.current().start;
                    self.advance();
                    if self.current().start != hash_start + 1 {
                        return Err(
                            self.syntax("whitespace is not allowed after '#' in a private name")
                        );
                    }
                    let name: Name = Rc::from(format!("#{}", self.property_name()?));
                    self.note_private_reference(&name, at)?;
                    expr = Expr::PrivateMember(Box::new((expr, name)));
                } else {
                    let name = self.property_name()?;
                    expr = Expr::Member(Box::new((expr, name)));
                }
            }
            if self.at_punct(P::LParen) {
                let args = self.arguments()?;
                expr = Expr::Call(Box::new(CallExpr {
                    callee: expr,
                    args,
                    pos,
                    eval: None,
                }));
            }
            push(&mut decorators, expr)?;
        }
        Ok(decorators)
    }

    /// A class expression. A name is the constructor's own binding, as for a named function.
    fn class_expression(&mut self) -> PResult<Expr> {
        self.advance();
        let start = self.prev_start;
        let name = if matches!(self.current().tok, Tok::Ident(_) | Tok::Keyword(Kw::Yield)) {
            Some(self.class_name()?)
        } else {
            None
        };
        Ok(Expr::Class(Box::new(self.class_tail(name, start)?)))
    }

    /// A class body after its name: the optional heritage, then the members. Fields are not
    /// supported yet.
    /// Records a reference to the private name `name`, which an enclosing class body must declare.
    fn note_private_reference(&mut self, name: &Name, pos: Pos) -> PResult<()> {
        match self.private_scopes.last_mut() {
            Some(scope) => {
                scope.referenced.push((Rc::clone(name), pos));
                Ok(())
            }
            None => Err(SourceError::at(
                SourceErrorKind::Syntax,
                "a private name is only valid inside a class body",
                pos.offset,
            )),
        }
    }

    /// Ends the innermost class body. A reference it does not declare moves to the enclosing class
    /// body, and one with no enclosing class is an early error.
    fn close_private_scope(&mut self) -> PResult<()> {
        let Some(scope) = self.private_scopes.pop() else {
            return Ok(());
        };
        let many = scope.declared.len() > 8 && scope.referenced.len() > 8;
        let declared: Option<HashSet<Name>> =
            many.then(|| scope.declared.iter().cloned().collect());
        for (name, pos) in scope.referenced {
            let known = match &declared {
                Some(declared) => declared.contains(&name),
                None => scope.declared.contains(&name),
            };
            if known {
                continue;
            }
            match self.private_scopes.last_mut() {
                Some(outer) => outer.referenced.push((name, pos)),
                None => {
                    return Err(SourceError::at(
                        SourceErrorKind::Syntax,
                        "undeclared private name",
                        pos.offset,
                    ));
                }
            }
        }
        Ok(())
    }

    /// `start` is the offset of the `class` keyword, where the class's source text begins.
    fn class_tail(&mut self, name: Option<Name>, start: u32) -> PResult<ClassNode> {
        let decorators = std::mem::take(&mut self.pending_decorators);
        let pos = self.pos();
        // Every part of a class is strict code.
        let saved_strict = core::mem::replace(&mut self.strict, true);
        let heritage = if self.at_kw(Kw::Extends) {
            self.advance();
            // The heritage can be another class.
            self.enter()?;
            let heritage = self.call_member();
            self.leave();
            Some(Box::new(heritage?))
        } else {
            None
        };
        let derived = heritage.is_some();
        self.expect_punct(P::LBrace, "expected '{'")?;
        let mut members = Vec::new();
        self.private_scopes.push(PrivateScope::default());
        while !self.eat_punct(P::RBrace) {
            if self.eat_punct(P::Semicolon) {
                continue;
            }
            push(&mut members, self.class_member(derived)?)?;
        }
        self.close_private_scope()?;
        // The class's text is the constructor's text (ECMA-262 15.7.14 step 13).
        let class_source = self.span_from(start);
        if members
            .iter()
            .any(|member| member.kind == ClassMemberKind::AutoAccessor)
        {
            members = expand_auto_accessors(members, pos)?;
        }
        let constructors = members
            .iter()
            .filter(|member| member.kind == ClassMemberKind::Constructor)
            .count();
        if constructors > 1 {
            return Err(self.syntax("a class may have only one constructor"));
        }
        if constructors == 0 {
            // A derived class without a constructor passes all of its arguments to the parent.
            // The internal name lets the compiler forward them without array iteration.
            let (rest, body) = if derived {
                let args: Name = Rc::from(crate::compiler::FORWARDED_ARGUMENTS);
                let forward = Expr::SuperCall(Box::new(SuperCall {
                    args: vec![Expr::Spread(Box::new(Expr::Ident(Rc::clone(&args), pos)))],
                    pos,
                }));
                (Some((args, pos)), vec![Stmt::Expr(forward)])
            } else {
                (None, Vec::new())
            };
            members.push(ClassMember {
                is_static: false,
                kind: ClassMemberKind::Constructor,
                key: PropKey::Named(Rc::from("constructor")),
                value: Expr::Function(Rc::new(FunctionNode {
                    source: None,
                    name: None,
                    params: Vec::new(),
                    defaults: Vec::new(),
                    rest: rest.map(Box::new),
                    body: RefCell::new(body),
                    is_arrow: false,
                    is_generator: false,
                    is_async: false,
                    is_method: false,
                    self_binding: false,
                    annex_b: Cell::new(false),
                    pos,
                })),
                decorators: Vec::new(),
            });
        }
        for member in &mut members {
            if member.kind != ClassMemberKind::Constructor {
                continue;
            }
            if let Expr::Function(function) = &mut member.value {
                // The constructor is the only function that the class name binds to.
                if let Some(function) = Rc::get_mut(function) {
                    function.name = name.clone();
                    function.self_binding = name.is_some();
                    function.source = Some(class_source);
                }
            }
        }
        // Fields and static blocks move into two initializer functions, in class-body order. The
        // instance initializer runs when a base constructor begins, and when `super(...)` returns
        // in a derived constructor. The static initializer runs after every method is defined.
        let initializer = |is_static: bool, body: Vec<Stmt>| ClassMember {
            is_static,
            kind: ClassMemberKind::Initializer,
            key: PropKey::Named(Rc::from(if is_static { "%static" } else { "%init" })),
            value: Expr::Function(Rc::new(FunctionNode {
                source: None,
                name: None,
                params: Vec::new(),
                defaults: Vec::new(),
                rest: None,
                body: RefCell::new(body),
                is_arrow: false,
                is_generator: false,
                is_async: false,
                is_method: false,
                self_binding: false,
                annex_b: Cell::new(false),
                pos,
            })),
            decorators: Vec::new(),
        };
        // A decorated class runs the initializers its decorators add (`DECORATED_*` bindings,
        // which the compiler fills).
        let decorated =
            !decorators.is_empty() || members.iter().any(|member| !member.decorators.is_empty());
        let mut decorated_fields = 0;
        let mut kept = list_of(members.len())?;
        let mut instance_body = Vec::new();
        let mut instance_methods = Vec::new();
        let mut static_body = Vec::new();
        let mut computed = 0;
        for mut member in members {
            match member.kind {
                ClassMemberKind::Field => {
                    let key = match &member.key {
                        PropKey::Named(name) => FieldKey::Named(Rc::clone(name)),
                        PropKey::Private(name) => FieldKey::Private(Rc::clone(name)),
                        PropKey::Computed(_) => {
                            computed += 1;
                            FieldKey::Computed(computed_field_name(computed - 1))
                        }
                        PropKey::Spread => return Err(self.syntax("expected a class field name")),
                    };
                    let mut value = std::mem::replace(&mut member.value, Expr::Hole);
                    let mut extra = None;
                    if !member.decorators.is_empty() {
                        // The initial value passes through the initializers the decorators
                        // returned, then the extra initializers they added run. The record of
                        // the field, which holds both, is the binding the member's value names.
                        let record: Name =
                            Rc::from(format!("{}{decorated_fields}", crate::ast::DECORATED_FIELD));
                        decorated_fields += 1;
                        if matches!(value, Expr::Hole) {
                            value = Expr::Unary(UnaryOp::Void, Box::new(Expr::Number(0.0)));
                        }
                        value = intrinsic_call(
                            Intrinsic::InitializeField,
                            vec![Expr::This(pos), Expr::Ident(Rc::clone(&record), pos), value],
                            pos,
                        );
                        extra = Some(Stmt::Expr(intrinsic_call(
                            Intrinsic::RunFieldInitializers,
                            vec![Expr::This(pos), Expr::Ident(Rc::clone(&record), pos)],
                            pos,
                        )));
                        member.value = Expr::Ident(record, pos);
                    }
                    let field = Stmt::Expr(Expr::InitField(Box::new((key, value))));
                    let body = if member.is_static {
                        &mut static_body
                    } else {
                        &mut instance_body
                    };
                    push(body, field)?;
                    if let Some(extra) = extra {
                        push(body, extra)?;
                    }
                    push(&mut kept, member)?;
                }
                ClassMemberKind::Method | ClassMemberKind::Accessor
                    if !member.is_static && matches!(member.key, PropKey::Private(_)) =>
                {
                    if let PropKey::Private(name) = &member.key {
                        let kind = PrivateElementKind::of(&member.value);
                        let hidden = private_element_name(kind, name);
                        let install = (kind, Rc::clone(name), hidden);
                        push(
                            &mut instance_methods,
                            Stmt::Expr(Expr::InitPrivate(Box::new(install))),
                        )?;
                    }
                    push(&mut kept, member)?;
                }
                ClassMemberKind::StaticBlock => {
                    let block = std::mem::replace(&mut member.value, Expr::Hole);
                    push(
                        &mut static_body,
                        Stmt::Expr(Expr::InvokeStatic(Box::new(block))),
                    )?;
                }
                _ => push(&mut kept, member)?,
            }
        }
        if decorated {
            // The extra initializers of decorated methods run after the private methods are
            // installed and before the fields; those of static methods before static fields.
            let run = |binding: &str| {
                Stmt::Expr(intrinsic_call(
                    Intrinsic::RunInitializers,
                    vec![Expr::This(pos), Expr::Ident(Rc::from(binding), pos)],
                    pos,
                ))
            };
            push(
                &mut instance_methods,
                run(crate::ast::DECORATED_INSTANCE_EXTRA),
            )?;
            static_body.insert(0, run(crate::ast::DECORATED_STATIC_EXTRA));
        }
        // Private methods and accessors are installed before any field is initialized.
        if instance_methods.is_empty() {
            instance_methods = instance_body;
        } else {
            if instance_methods.try_reserve(instance_body.len()).is_err() {
                return Err(SourceError::out_of_memory());
            }
            instance_methods.append(&mut instance_body);
        }
        let has_instance = !instance_methods.is_empty();
        if has_instance {
            push(&mut kept, initializer(false, instance_methods))?;
        }
        if !static_body.is_empty() {
            push(&mut kept, initializer(true, static_body))?;
        }
        if has_instance && !derived {
            for member in &mut kept {
                if member.kind != ClassMemberKind::Constructor {
                    continue;
                }
                if let Expr::Function(function) = &mut member.value {
                    if let Some(function) = Rc::get_mut(function) {
                        let mut body = function.body.borrow_mut();
                        let at = body
                            .iter()
                            .take_while(|stmt| matches!(stmt, Stmt::Expr(Expr::Str(..))))
                            .count();
                        body.insert(at, Stmt::Expr(Expr::InitFields));
                    }
                }
            }
        }
        self.strict = saved_strict;
        Ok(ClassNode {
            heritage,
            members: kept,
            name,
            decorators,
        })
    }

    /// One class member, after its decorators: a method, an accessor, a field, a static block
    /// or the constructor. Neither of the last two may be decorated.
    fn class_member(&mut self, derived: bool) -> PResult<ClassMember> {
        let decorators = self.decorator_list()?;
        let mut member = self.class_element(derived)?;
        if !decorators.is_empty()
            && matches!(
                member.kind,
                ClassMemberKind::Constructor | ClassMemberKind::StaticBlock
            )
        {
            return Err(self.syntax("a constructor or static block cannot be decorated"));
        }
        member.decorators = decorators;
        Ok(member)
    }

    /// One class member without its decorators.
    fn class_element(&mut self, derived: bool) -> PResult<ClassMember> {
        let pos = self.pos();
        let is_static = self.at_word("static")
            && !matches!(
                self.peek_tok(1),
                Tok::Punct(P::LParen | P::Semicolon | P::RBrace | P::Assign)
            );
        if is_static {
            self.advance();
        }
        // A method's text starts after `static`, at `get`, `set`, `async`, `*` or its name.
        let method_start = self.current().start;
        if is_static && self.at_punct(P::LBrace) {
            // The body of a static block is a function body, one level inside the forbidden depth.
            let saved_arguments = self.arguments_forbidden.replace(self.function_depth + 1);
            let saved_await = self.await_reserved.replace(self.function_depth + 1);
            self.static_block_pending = true;
            let body = self.function_body_in(FnContext::Method, false, false);
            self.static_block_pending = false;
            self.await_reserved = saved_await;
            self.arguments_forbidden = saved_arguments;
            let body = body?;
            let value = Expr::Function(Rc::new(FunctionNode {
                source: None,
                name: None,
                params: Vec::new(),
                defaults: Vec::new(),
                rest: None,
                body: RefCell::new(body),
                is_arrow: false,
                is_generator: false,
                is_async: false,
                is_method: false,
                self_binding: false,
                annex_b: Cell::new(false),
                pos,
            }));
            return Ok(ClassMember {
                is_static: true,
                kind: ClassMemberKind::StaticBlock,
                key: PropKey::Named(Rc::from("static")),
                value,
                decorators: Vec::new(),
            });
        }
        // `accessor name` declares an auto-accessor; `accessor` alone, or before a line break, is a
        // field or method named `accessor`.
        let auto_accessor = self.at_word("accessor")
            && !self.newline_before_peek(1)
            && !matches!(
                self.peek_tok(1),
                Tok::Punct(P::LParen | P::Semicolon | P::RBrace | P::Assign)
            );
        if auto_accessor {
            self.advance();
        }
        // `get` then a line break then `*` is a field named `get` that ASI ends, since no
        // accessor is a generator.
        let accessor = if !auto_accessor
            && (self.at_word("get") || self.at_word("set"))
            && !matches!(
                self.peek_tok(1),
                Tok::Punct(P::LParen | P::Semicolon | P::RBrace | P::Assign)
            )
            && !(self.newline_before_peek(1) && matches!(self.peek_tok(1), Tok::Punct(P::Star)))
        {
            let setter = matches!(&self.current().tok, Tok::Ident(name) if &**name == "set");
            self.advance();
            Some(setter)
        } else {
            None
        };
        let is_async = !auto_accessor
            && self.at_word("async")
            && !self.newline_before_peek(1)
            && !matches!(
                self.peek_tok(1),
                Tok::Punct(P::LParen | P::Semicolon | P::RBrace | P::Assign)
            );
        if is_async {
            self.advance();
        }
        let generator = !auto_accessor && self.eat_punct(P::Star);
        let key = if self.at_punct(P::Hash) {
            let hash_start = self.current().start;
            self.advance();
            if self.current().start != hash_start + 1 {
                return Err(self.syntax("whitespace is not allowed after '#' in a private name"));
            }
            let name: Name = Rc::from(format!("#{}", self.property_name()?));
            if &*name == "#constructor" {
                return Err(
                    self.syntax("a class may not have a private member named '#constructor'")
                );
            }
            if let Some(scope) = self.private_scopes.last_mut() {
                scope.declared.push(Rc::clone(&name));
            }
            PropKey::Private(name)
        } else {
            self.property_key()?
        };
        if let PropKey::Named(name) = &key {
            if is_static && &**name == "prototype" {
                return Err(self.syntax("a static class member may not be named 'prototype'"));
            }
            if !self.at_punct(P::LParen) && &**name == "constructor" {
                return Err(self.syntax("a class field may not be named 'constructor'"));
            }
        }
        if !self.at_punct(P::LParen) {
            if accessor.is_some() || is_async || generator {
                return Err(self.syntax("expected '('"));
            }
            // The initializer runs later, from the class's instance or static initializer. It is
            // parsed as a method body, where `new.target` and `super` are valid.
            let value = if self.eat_punct(P::Assign) {
                let saved = std::mem::replace(&mut self.home, FnContext::Method);
                let saved_arguments = self.arguments_forbidden.replace(self.function_depth);
                // The initializer is evaluated as a method of its own, outside any enclosing
                // async function, so `await` there is not an await expression.
                let saved_async = core::mem::replace(&mut self.in_async, false);
                let init = self.assignment(true);
                self.in_async = saved_async;
                self.arguments_forbidden = saved_arguments;
                self.home = saved;
                init?
            } else {
                Expr::Hole
            };
            // A field ends at a semicolon, at the end of the class body, or at a line break.
            if !self.eat_punct(P::Semicolon)
                && !self.at_punct(P::RBrace)
                && !self.current().newline_before
            {
                return Err(self.syntax("expected ';' after a class field"));
            }
            return Ok(ClassMember {
                is_static,
                kind: if auto_accessor {
                    ClassMemberKind::AutoAccessor
                } else {
                    ClassMemberKind::Field
                },
                key,
                value,
                decorators: Vec::new(),
            });
        }
        if auto_accessor {
            return Err(self.syntax("an accessor field cannot be a method"));
        }
        let named_constructor =
            matches!(&key, PropKey::Named(name) if &**name == "constructor") && !is_static;
        if named_constructor && (accessor.is_some() || is_async || generator) {
            return Err(self.syntax("a class constructor is a plain method"));
        }
        if accessor.is_some() && (is_async || generator) {
            return Err(self.syntax("an accessor cannot be a generator or async"));
        }
        let context = if named_constructor && derived {
            FnContext::DerivedConstructor
        } else {
            FnContext::Method
        };
        let Params {
            names,
            defaults,
            rest,
            patterns,
        } = self.function_parameters(context, generator, is_async)?;
        self.check_parameters(&names, &rest, &defaults, !patterns.is_empty(), true)?;
        if let Some(setter) = accessor {
            self.check_accessor(&names, &rest, setter)?;
        }
        let body = with_parameter_bindings(
            patterns,
            self.function_body_in(context, generator, is_async)?,
        );
        let name = match &key {
            PropKey::Named(name) => Some(Rc::clone(name)),
            PropKey::Private(name) => Some(Rc::clone(name)),
            PropKey::Computed(_) | PropKey::Spread => None,
        };
        let function = Rc::new(FunctionNode {
            source: Some(self.span_from(method_start)),
            name,
            params: names,
            defaults,
            rest: rest.map(Box::new),
            body: RefCell::new(body),
            is_arrow: false,
            is_generator: generator,
            is_async,
            is_method: !named_constructor,
            self_binding: false,
            annex_b: Cell::new(false),
            pos,
        });
        let (kind, value) = if named_constructor {
            (ClassMemberKind::Constructor, Expr::Function(function))
        } else if let Some(setter) = accessor {
            (
                ClassMemberKind::Accessor,
                Expr::Accessor { setter, function },
            )
        } else {
            (ClassMemberKind::Method, Expr::Function(function))
        };
        Ok(ClassMember {
            is_static,
            kind,
            key,
            value,
            decorators: Vec::new(),
        })
    }

    fn object_literal(&mut self) -> PResult<Expr> {
        let literal_start = self.current().start;
        self.advance();
        let mut unpatternable = false;
        let mut properties = Vec::new();
        // Set when the last property is a rest property followed by a comma.
        let mut comma_after_rest = false;
        let mut proto_seen = false;
        while !self.at_punct(P::RBrace) {
            comma_after_rest = false;
            if self.eat_punct(P::Ellipsis) {
                let start = self.current().start;
                let value = self.assignment(true)?;
                unpatternable |= self.blocks_pattern(start, &value);
                push(&mut properties, (PropKey::Spread, value))?;
                if !self.eat_punct(P::Comma) {
                    break;
                }
                comma_after_rest = true;
                continue;
            }
            let pos = self.pos();
            let shorthand_allowed = self.at_identifier_reference();
            let accessor = if (self.at_word("get") || self.at_word("set"))
                && !matches!(
                    self.peek_tok(1),
                    Tok::Punct(P::Colon | P::Comma | P::RBrace | P::LParen)
                ) {
                let setter = matches!(&self.current().tok, Tok::Ident(name) if &**name == "set");
                self.advance();
                Some(setter)
            } else {
                None
            };
            let is_async = self.at_word("async")
                && !self.newline_before_peek(1)
                && !matches!(
                    self.peek_tok(1),
                    Tok::Punct(P::Colon | P::Comma | P::RBrace | P::LParen)
                );
            if is_async {
                self.advance();
            }
            let generator = self.eat_punct(P::Star);
            if accessor.is_some() && (is_async || generator) {
                return Err(self.syntax("an accessor cannot be a generator or async"));
            }
            let key_error = self.syntax("duplicate __proto__ property in an object literal");
            let mut key = self.property_key()?;
            if (generator || is_async) && !self.at_punct(P::LParen) {
                return Err(self.syntax("expected '('"));
            }
            let is_proto = matches!(&key, PropKey::Named(name) if &**name == "__proto__");
            let mut colon_property = false;
            let value = if let Some(setter) = accessor {
                if !self.at_punct(P::LParen) {
                    return Err(self.syntax("expected '('"));
                }
                let Params {
                    names,
                    defaults,
                    rest,
                    patterns,
                } = self.function_parameters(FnContext::ObjectMethod, false, false)?;
                self.check_accessor(&names, &rest, setter)?;
                self.check_parameters(&names, &rest, &defaults, !patterns.is_empty(), true)?;
                let body = with_parameter_bindings(
                    patterns,
                    self.function_body_in(FnContext::ObjectMethod, false, false)?,
                );
                let name = match &key {
                    PropKey::Named(name) => Some(Rc::clone(name)),
                    PropKey::Computed(_) | PropKey::Spread | PropKey::Private(_) => None,
                };
                Expr::Accessor {
                    setter,
                    function: Rc::new(FunctionNode {
                        source: Some(self.span_from(pos.offset)),
                        name,
                        params: names,
                        defaults,
                        rest: rest.map(Box::new),
                        body: RefCell::new(body),
                        is_arrow: false,
                        is_generator: false,
                        is_async: false,
                        is_method: true,
                        self_binding: false,
                        annex_b: Cell::new(false),
                        pos,
                    }),
                }
            } else if self.eat_punct(P::Colon) {
                // `__proto__: value` sets the prototype, and only one may (13.2.5.1).
                colon_property = true;
                if is_proto {
                    if proto_seen {
                        self.cover_errors.push(key_error);
                    }
                    proto_seen = true;
                }
                let start = self.current().start;
                let value = self.assignment(true)?;
                unpatternable |= self.blocks_pattern(start, &value);
                value
            } else if self.at_punct(P::LParen) {
                let Params {
                    names,
                    defaults,
                    rest,
                    patterns,
                } = self.function_parameters(FnContext::ObjectMethod, generator, is_async)?;
                self.check_parameters(&names, &rest, &defaults, !patterns.is_empty(), true)?;
                let body = with_parameter_bindings(
                    patterns,
                    self.function_body_in(FnContext::ObjectMethod, generator, is_async)?,
                );
                let name = match &key {
                    PropKey::Named(name) => Some(Rc::clone(name)),
                    PropKey::Computed(_) | PropKey::Spread | PropKey::Private(_) => None,
                };
                Expr::Function(Rc::new(FunctionNode {
                    source: Some(self.span_from(pos.offset)),
                    name,
                    params: names,
                    defaults,
                    rest: rest.map(Box::new),
                    body: RefCell::new(body),
                    is_arrow: false,
                    is_generator: generator,
                    is_async,
                    is_method: true,
                    self_binding: false,
                    annex_b: Cell::new(false),
                    pos,
                }))
            } else {
                if !shorthand_allowed {
                    return Err(self.syntax("object shorthand requires an identifier"));
                }
                match &key {
                    PropKey::Named(name) => {
                        if (self.strict && Self::is_strict_reserved(name))
                            || &**name == "enum"
                            || (&**name == "await" && self.await_reserved_here())
                        {
                            return Err(self.syntax(
                                "a reserved word may not be used as a shorthand property in strict code",
                            ));
                        }
                        let shorthand = Expr::Ident(Rc::clone(name), pos);
                        if self.at_punct(P::Assign) {
                            // `{a = 1}` is only valid as a pattern, where the parser converts it.
                            let error = self.syntax("invalid shorthand property initializer");
                            self.cover_errors.push(error);
                            self.advance();
                            let default = self.assignment(true)?;
                            Expr::Assign {
                                op: None,
                                target: Box::new(shorthand),
                                value: Box::new(default),
                            }
                        } else {
                            shorthand
                        }
                    }
                    PropKey::Computed(_) | PropKey::Spread | PropKey::Private(_) => {
                        return Err(self.syntax("expected ':'"));
                    }
                }
            };
            // Only `__proto__: value` sets the prototype: a shorthand or a method of that name is
            // an own property, which a computed key of the same name defines.
            if is_proto && !colon_property && !matches!(value, Expr::Accessor { .. }) {
                let units: Rc<[u16]> = "__proto__".encode_utf16().collect::<Vec<u16>>().into();
                key = PropKey::Computed(Expr::Str(units, false));
            }
            push(&mut properties, (key, value))?;
            if !self.eat_punct(P::Comma) {
                break;
            }
        }
        self.expect_punct(P::RBrace, "expected '}'")?;
        if unpatternable {
            self.unpatternable.push(literal_start);
        }
        Ok(Expr::Object(properties.into(), comma_after_rest))
    }
}

/// A call of an engine-internal function, which a decorated class makes.
fn intrinsic_call(intrinsic: Intrinsic, args: Vec<Expr>, pos: Pos) -> Expr {
    Expr::Call(Box::new(CallExpr {
        callee: Expr::Intrinsic(intrinsic),
        args,
        pos,
        eval: None,
    }))
}

/// A labelled statement. A labelled function declaration (allowed only where the parser
/// already checked it) declares and hoists exactly like the bare declaration, and no
/// `break` or `continue` can target its labels, so the labels are dropped.
fn labelled(name: Name, body: Stmt) -> Stmt {
    match body {
        Stmt::Function(_) => body,
        body => Stmt::Labeled(name, Box::new(body)),
    }
}

/// Expands each `accessor` field of a class body into a field of hidden private storage that
/// takes its initializer and decorators, then a getter and a setter of its name that read and
/// write that storage (ECMA-262 ClassElement : `accessor` ClassElementName Initializer). A computed name is
/// evaluated once, into a hidden binding that both read.
fn expand_auto_accessors(members: Vec<ClassMember>, pos: Pos) -> PResult<Vec<ClassMember>> {
    let mut expanded = list_of(members.len() + 2)?;
    let mut count = 0;
    for member in members {
        if member.kind != ClassMemberKind::AutoAccessor {
            push(&mut expanded, member)?;
            continue;
        }
        // No source name contains `%`, so neither name can clash with one.
        let storage: Name = Rc::from(format!("#%accessor{count}"));
        // The storage comes first and carries the decorators, so a decorated class evaluates
        // them before the key, as ClassElementEvaluation does.
        expanded.push(ClassMember {
            is_static: member.is_static,
            kind: ClassMemberKind::Field,
            key: PropKey::Private(Rc::clone(&storage)),
            value: member.value,
            decorators: member.decorators,
        });
        let key = match member.key {
            PropKey::Computed(expr) => {
                let hidden: Name = Rc::from(format!("%accessor-key{count}"));
                expanded.push(ClassMember {
                    is_static: member.is_static,
                    kind: ClassMemberKind::ComputedKey,
                    key: PropKey::Computed(expr),
                    value: Expr::Ident(Rc::clone(&hidden), pos),
                    decorators: Vec::new(),
                });
                PropKey::Computed(Expr::Ident(hidden, pos))
            }
            key => key,
        };
        count += 1;
        let name = match &key {
            PropKey::Named(name) | PropKey::Private(name) => Some(Rc::clone(name)),
            PropKey::Computed(_) | PropKey::Spread => None,
        };
        let read = || Expr::PrivateMember(Box::new((Expr::This(pos), Rc::clone(&storage))));
        let value: Name = Rc::from("value");
        let accessor = |setter: bool, params: Vec<(Name, Pos)>, body: Vec<Stmt>| Expr::Accessor {
            setter,
            function: Rc::new(FunctionNode {
                source: None,
                name: name.clone(),
                defaults: Vec::new(),
                params,
                rest: None,
                body: RefCell::new(body),
                is_arrow: false,
                is_generator: false,
                is_async: false,
                is_method: true,
                self_binding: false,
                annex_b: Cell::new(false),
                pos,
            }),
        };
        let getter = accessor(false, Vec::new(), vec![Stmt::Return(Some(read()))]);
        let setter = accessor(
            true,
            vec![(Rc::clone(&value), pos)],
            vec![Stmt::Expr(Expr::Assign {
                op: None,
                target: Box::new(read()),
                value: Box::new(Expr::Ident(value, pos)),
            })],
        );
        for value in [getter, setter] {
            expanded.push(ClassMember {
                is_static: member.is_static,
                kind: ClassMemberKind::Accessor,
                key: match &key {
                    PropKey::Computed(Expr::Ident(hidden, at)) => {
                        PropKey::Computed(Expr::Ident(Rc::clone(hidden), *at))
                    }
                    PropKey::Named(name) => PropKey::Named(Rc::clone(name)),
                    PropKey::Private(name) => PropKey::Private(Rc::clone(name)),
                    _ => PropKey::Spread,
                },
                value,
                decorators: Vec::new(),
            });
        }
    }
    Ok(expanded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str) -> PResult<Vec<Stmt>> {
        Parser::new(source).parse_script()
    }

    #[test]
    fn parses_precedence_and_associativity() {
        let body = parse("a = 1 + 2 * 3 ** 2 ** 2").expect("parses");
        let Stmt::Expr(Expr::Assign { value, .. }) = &body[0] else {
            panic!("assignment expected");
        };
        let Expr::Binary(BinOp::Add, _, product) = &**value else {
            panic!("addition expected");
        };
        let Expr::Binary(BinOp::Mul, _, power) = &**product else {
            panic!("multiplication expected");
        };
        let Expr::Binary(BinOp::Exp, _, inner) = &**power else {
            panic!("exponent expected");
        };
        assert!(matches!(&**inner, Expr::Binary(BinOp::Exp, ..)));
    }

    #[test]
    fn parses_arrows_and_automatic_semicolons() {
        let body =
            parse("let f = (a, b) => a + b\nlet g = x => { return x }\nf(1, 2)").expect("parses");
        assert_eq!(body.len(), 3);
        let Stmt::Decl(_, declarators) = &body[1] else {
            panic!("declaration expected");
        };
        assert!(matches!(
            declarators[0].init,
            Some(Expr::Function(ref function)) if function.is_arrow
        ));
    }

    #[test]
    fn return_and_restricted_productions() {
        assert!(parse("return 1").is_err());
        let body = parse("function f() { return\n1 }").expect("parses");
        let Stmt::Function(function) = &body[0] else {
            panic!("function expected");
        };
        assert!(matches!(function.body.borrow()[0], Stmt::Return(None)));
    }

    #[test]
    fn lexer_errors_take_precedence_over_parse_errors() {
        // Tokens are lexed on demand, but the reported error is the same as when the whole
        // source was lexed first.
        for source in [
            "var = 1; 'open",
            "var a = 1; 'open",
            "(a, b) => ; 1 + \"open",
        ] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}");
            assert_eq!(error.message, "unterminated string literal", "{source}");
        }
        assert_eq!(
            parse("var = 1;").expect_err("parse error").message,
            "expected identifier"
        );
        // Arrow detection may read many tokens ahead.
        let params = (0..1000)
            .map(|i| format!("p{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        assert!(parse(&format!("var f = ({params}) => p0;")).is_ok());
    }

    #[test]
    fn deep_nesting_is_a_deterministic_error() {
        let source = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
        let error = parse(&source).expect_err("too deep");
        assert_eq!(error.message, "nesting too deep");
        let source = format!("{}1", "-".repeat(10_000));
        assert_eq!(
            parse(&source).expect_err("too deep").message,
            "nesting too deep"
        );
        let source = format!("{}{}", "{".repeat(10_000), "}".repeat(10_000));
        assert_eq!(
            parse(&source).expect_err("too deep").message,
            "nesting too deep"
        );
    }

    #[test]
    fn switch_statements_parse_with_at_most_one_default() {
        for source in [
            "switch (x) {}",
            "switch (x) { case 1: y(); break; default: z(); case 2: }",
            "switch (x) { default: }",
        ] {
            parse(source).expect(source);
        }
        for source in [
            "switch (x) { default: default: }",
            "switch (x) { y(); }",
            "switch x {}",
            "switch (x) { case 1 }",
        ] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}");
        }
    }

    #[test]
    fn for_in_loops_parse_with_declared_or_assigned_targets() {
        for source in [
            "for (var k in o) {}",
            "for (let k in o) {}",
            "for (const k in o) {}",
            "for (k in o) {}",
            "for (o.k in p) {}",
            "for (a[0] in p) {}",
            "for (k in o, p) {}",
        ] {
            parse(source).expect(source);
        }
        for source in ["for (var a, b in o) {}", "for (1 in o) {}"] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}");
        }
        // Annex B.3.5 keeps a sloppy `var` initializer; strict code rejects it.
        parse("for (var k = 1 in o) {}").expect("initialized binding");
        let error = parse("'use strict'; for (var k = 1 in o) {}").expect_err("strict initializer");
        assert_eq!(error.kind, SourceErrorKind::Syntax);
        parse("for (x of y) {}").expect("for-of");
    }

    #[test]
    fn unsupported_features_are_reported_as_such() {
        parse("try {} finally {}").expect("try with finally");
        parse("class A { constructor() {} static m() {} get g() { return 1; } }")
            .expect("class members");
        parse("for (let [a] of b) {}").expect("destructuring for-of binding");
        parse("f`t${1}`").expect("tagged template");
        parse("with (a) {}").expect("with statement");
        parse("a?.b.c(d)?.[e]").expect("optional chaining");
        let error = parse("for (let [a] = [1] of b) {}").expect_err("initialized for-of binding");
        assert_eq!(error.kind, SourceErrorKind::Syntax);
    }

    #[test]
    fn rest_elements_and_for_in_initializers_are_early_errors() {
        for source in [
            "[...x = 1] = [];",
            "({...x = 1} = {});",
            "({...{a}} = {});",
            "for ([...x = 1] in o) {}",
            "for (let k = 1 in o) {}",
            "for (var [a] = [1] in o) {}",
            "[...x,] = [];",
            "({...x,} = {});",
            "for ([...x,] of o) {}",
        ] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}");
        }
        for source in [
            "[...x] = [];",
            "({...x} = {});",
            "[...[a]] = [[]];",
            "for ([...x] in o) {}",
            "[...x,];",
            "({...x,});",
        ] {
            parse(source).expect(source);
        }
    }

    #[test]
    fn heritage_and_super_follow_their_context() {
        parse("class A extends B { constructor() { super(); } m() { return super.m; } }")
            .expect("derived class");
        parse("class A extends B { constructor() { () => super(); } }").expect("arrow super call");
        parse("var o = { m() { return super.x; } };").expect("super in an object literal method");
        parse("function F() { return new.target; }").expect("new.target in a function");
        for source in [
            "super.x",
            "new.target",
            "function F() { super.x; }",
            "class A { m() { super(); } }",
            "class A extends B { m() { super(); } }",
        ] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}");
        }
        for source in [
            "class A extends B { m() { super.x = 1; } }",
            "class A extends B { m() { super.x++; } }",
            "class A extends B { m() { delete super.x; } }",
            "class A extends B { m() { for (super.x in o) {} } }",
        ] {
            parse(source).expect(source);
        }
    }
}
