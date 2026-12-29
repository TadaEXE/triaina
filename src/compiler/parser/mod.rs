mod declaration;
pub use declaration::{parse_file, parse_gate};
lalrpop_util::lalrpop_mod!(#[allow(clippy::type_complexity)] pub grammar, "/compiler/parser/grammar.rs");
