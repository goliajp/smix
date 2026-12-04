use super::*;

// --------------------------------------------------------------------
// AST + Parser
// --------------------------------------------------------------------

/// Which relational comparison. Named rather than four AST variants
/// because all four share one evaluation and one set of type rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ordering {
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Expr {
    Literal(Value),
    /// `output` then chain of `.field` / `["key"]` accessors (paths flat).
    OutputAccess(Vec<String>),
    /// Bare `${NAME}` — resolved from `Context.env`.
    EnvAccess(String),
    Not(Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
    NotEq(Box<Expr>, Box<Expr>),
    /// `<` `<=` `>` `>=`. One variant carrying the operator rather than
    /// four, because all four evaluate through the same comparison and
    /// the same type rules.
    Compare(Ordering, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    /// `<expr>.contains(<expr>)`
    Contains(Box<Expr>, Box<Expr>),
}

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }
    fn advance(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    pub(super) fn parse_or(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::OrOr)) {
            self.advance();
            let right = self.parse_and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.parse_eq()?;
        while matches!(self.peek(), Some(Token::AndAnd)) {
            self.advance();
            let right = self.parse_eq()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.parse_rel()?;
        loop {
            match self.peek() {
                Some(Token::EqEq) => {
                    self.advance();
                    let right = self.parse_rel()?;
                    left = Expr::Eq(Box::new(left), Box::new(right));
                }
                Some(Token::NotEq) => {
                    self.advance();
                    let right = self.parse_rel()?;
                    left = Expr::NotEq(Box::new(left), Box::new(right));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    /// Relational comparison, binding tighter than equality so
    /// `a < b == c` groups the way it reads.
    fn parse_rel(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Lt) => Ordering::Lt,
                Some(Token::Le) => Ordering::Le,
                Some(Token::Gt) => Ordering::Gt,
                Some(Token::Ge) => Ordering::Ge,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::Compare(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ExprError> {
        if matches!(self.peek(), Some(Token::Bang)) {
            self.advance();
            let inner = self.parse_unary()?;
            Ok(Expr::Not(Box::new(inner)))
        } else {
            self.parse_postfix()
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.parse_primary()?;
        // chain `.contains(<expr>)` postfix
        while matches!(self.peek(), Some(Token::Dot)) {
            self.advance();
            // expect Ident("contains") then "(" expr ")"
            let m = match self.advance() {
                Some(Token::Ident(name)) => name,
                other => {
                    return Err(ExprError::UnexpectedToken {
                        snippet: format!("{other:?}"),
                    });
                }
            };
            if m != "contains" {
                return Err(ExprError::UnsupportedPattern {
                    snippet: format!(".{m}(...)"),
                    hint: UNSUPPORTED_HINT.to_string(),
                });
            }
            if !matches!(self.advance(), Some(Token::LParen)) {
                return Err(ExprError::UnexpectedToken {
                    snippet: "expected '(' after .contains".to_string(),
                });
            }
            let arg = self.parse_or()?;
            if !matches!(self.advance(), Some(Token::RParen)) {
                return Err(ExprError::UnexpectedToken {
                    snippet: "expected ')' closing .contains".to_string(),
                });
            }
            left = Expr::Contains(Box::new(left), Box::new(arg));
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<Expr, ExprError> {
        let tok = self.advance().ok_or(ExprError::EmptyExpression)?;
        match tok {
            Token::True => Ok(Expr::Literal(Value::Bool(true))),
            Token::False => Ok(Expr::Literal(Value::Bool(false))),
            Token::Null => Ok(Expr::Literal(Value::Null)),
            Token::StringLit(s) => Ok(Expr::Literal(Value::String(s))),
            Token::NumberLit(n) => Ok(Expr::Literal(Value::Number(n))),
            Token::LParen => {
                let inner = self.parse_or()?;
                if !matches!(self.advance(), Some(Token::RParen)) {
                    return Err(ExprError::UnexpectedToken {
                        snippet: "expected ')'".to_string(),
                    });
                }
                Ok(inner)
            }
            Token::Ident(name) => {
                if name == "output" {
                    // The output store is a flat map<String, Value>
                    // (no nested objects). Take the first `.<ident>` or
                    // `["key"]` as the key; further `.<...>` chains go
                    // to postfix (.contains) or are rejected at eval
                    // time (nested path).
                    let key = match self.peek() {
                        Some(Token::Dot) => {
                            self.advance();
                            match self.advance() {
                                Some(Token::Ident(field)) => field,
                                other => {
                                    return Err(ExprError::UnexpectedToken {
                                        snippet: format!("{other:?}"),
                                    });
                                }
                            }
                        }
                        Some(Token::LBracket) => {
                            self.advance();
                            let k = match self.advance() {
                                Some(Token::StringLit(s)) => s,
                                other => {
                                    return Err(ExprError::UnexpectedToken {
                                        snippet: format!("{other:?}"),
                                    });
                                }
                            };
                            if !matches!(self.advance(), Some(Token::RBracket)) {
                                return Err(ExprError::UnexpectedToken {
                                    snippet: "expected ']'".to_string(),
                                });
                            }
                            k
                        }
                        _ => {
                            return Err(ExprError::UnsupportedPattern {
                                snippet: "output".to_string(),
                                hint: "use `output.<field>` or `output[\"key\"]`".to_string(),
                            });
                        }
                    };
                    Ok(Expr::OutputAccess(vec![key]))
                } else {
                    // Bare `${NAME}` binds to Context.env — CLI
                    // `--env NAME=VAL` flags + the inherited process
                    // env. Nested access (`${FOO.bar}`) is not
                    // supported for env vars.
                    Ok(Expr::EnvAccess(name))
                }
            }
            other => Err(ExprError::UnexpectedToken {
                snippet: format!("{other:?}"),
            }),
        }
    }
}
