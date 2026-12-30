/// Built-ins and their accepted argument counts.
pub const BUILTINS: &[(&str, usize)] = &[
    ("DISPLAY", 1),
    ("INPUT", 0),
    ("RANDOM", 2),
    ("LENGTH", 1),
    ("APPEND", 2),
    ("INSERT", 3),
    ("REMOVE", 2),
    ("CAN_MOVE", 1),
    ("MOVE_FORWARD", 0),
    ("ROTATE_LEFT", 0),
    ("ROTATE_RIGHT", 0),
];

pub const LANGUAGE_KEYWORDS: &[&str] = &[
    "DISPLAY",
    "INPUT",
    "RANDOM",
    "LENGTH",
    "APPEND",
    "INSERT",
    "REMOVE",
    "CAN_MOVE",
    "MOVE_FORWARD",
    "ROTATE_LEFT",
    "ROTATE_RIGHT",
    "IF",
    "ELSE",
    "REPEAT",
    "UNTIL",
    "TIMES",
    "FOR",
    "EACH",
    "IN",
    "PROCEDURE",
    "RETURN",
    "TRUE",
    "FALSE",
    "AND",
    "OR",
    "NOT",
    "MOD",
];

pub(crate) fn builtin(name: &str) -> Option<(&'static str, usize)> {
    BUILTINS
        .iter()
        .copied()
        .find(|(builtin, _)| name.eq_ignore_ascii_case(builtin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_is_in_the_keyword_catalog() {
        for &(name, arity) in BUILTINS {
            assert!(LANGUAGE_KEYWORDS.contains(&name));
            assert_eq!(builtin(&name.to_lowercase()), Some((name, arity)));
        }
    }
}
