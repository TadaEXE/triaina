pub mod parser;

use lalrpop_util::lalrpop_mod;

lalrpop_mod!(pub grammar, "/compiler/parser/grammar.rs");

