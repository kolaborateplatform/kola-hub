//! Hostile input: formulas and cells built to crash the program or burn time. The program aborts on
//! a panic, so each of these must come back as an error value, quickly.

use super::*;
use proptest::prelude::*;

const NAME: Value = Value::Err(CalcError::Name);
const VALUE: Value = Value::Err(CalcError::Value);
const REF: Value = Value::Err(CalcError::Ref);

fn eval_in(cells: &[(&str, &str)], f: &str) -> Value {
    let mut s = Sheet::new();
    for (at, text) in cells {
        let (c, r) = parse_cell_ref(at).unwrap();
        s.set(c, r, text);
    }
    let (c, r) = parse_cell_ref("Z99").unwrap();
    s.set(c, r, &format!("={f}"));
    s.get(c, r)
}

fn ev(f: &str) -> Value {
    eval_in(&[], f)
}

#[test]
fn long_flat_chains_are_refused_not_walked_deeply() {
    assert_eq!(ev(&["\"a\""; 4000].join("&")), NAME);
    assert_eq!(ev(&["1"; 4000].join("+")), NAME);
    assert_eq!(ev(&format!("1{}", "%".repeat(4000))), NAME);
    assert_eq!(ev(&["\"a\""; 100].join("&")), Value::Text("a".repeat(100)));
}

#[test]
fn wildcard_criteria_take_linear_time() {
    let text = "a".repeat(60);
    let pattern = format!("{}b", "*a".repeat(100));
    let f = format!("COUNTIF(A1:A1, \"{pattern}\")");
    assert_eq!(eval_in(&[("A1", &text)], &f), Value::Num(0.0));
    assert_eq!(
        eval_in(&[("A1", "abcabc")], "COUNTIF(A1:A1, \"a*c?b*\")"),
        Value::Num(1.0)
    );
}

#[test]
fn the_wildcard_escape_is_not_calculated() {
    assert_eq!(eval_in(&[("A1", "a*")], "COUNTIF(A1:A1, \"a~*\")"), NAME);
    let long = format!("COUNTIF(A1:A1, \"{}*\")", "a".repeat(300));
    assert_eq!(eval_in(&[("A1", "a")], &long), NAME);
}

#[test]
fn many_big_range_reads_in_one_formula_run_out_of_allowance() {
    let one = "SUM(A1:B500000)";
    assert_eq!(ev(&[one; 3].join("+")), Value::Num(0.0));
    assert_eq!(ev(&[one; 5].join("+")), NAME);
}

#[test]
fn let_that_would_grow_too_big_stops_before_building() {
    let mut f = String::from("LET(a,\"x\"&\"x\"");
    let mut prev = 'a';
    for next in 'b'..='z' {
        f.push_str(&format!(",{next},{prev}&{prev}&{prev}"));
        prev = next;
    }
    f.push_str(&format!(",{prev})"));
    assert_eq!(ev(&f), VALUE);
}

#[test]
fn text_results_stop_at_the_cell_limit() {
    let big = "REPT(\"a\",20000)";
    assert_eq!(ev(&format!("{big}&{big}")), VALUE);
    assert_eq!(ev(&format!("CONCAT({big},{big})")), VALUE);
    assert_eq!(ev(&format!("TEXTJOIN(\",\",TRUE,{big},{big})")), VALUE);
    assert_eq!(
        ev("SUBSTITUTE(REPT(\"a\",30000),\"a\",REPT(\"b\",100))"),
        VALUE
    );
    assert_eq!(
        ev("SUBSTITUTE(\"abab\",\"b\",\"-\",2)"),
        Value::Text("ab a-".replace(' ', ""))
    );
    assert_eq!(ev(&format!("LEN({big}&\"b\")")), Value::Num(20001.0));
}

#[test]
fn rept_refuses_huge_counts() {
    assert_eq!(ev("REPT(\"a\",1E300)"), VALUE);
    assert_eq!(ev("REPT(\"\",1E300)"), Value::Text(String::new()));
    assert_eq!(ev("REPT(\"a\",-1)"), VALUE);
}

#[test]
fn hlookup_past_the_table_is_a_reference_error() {
    let cells = [("A1", "1"), ("B1", "2"), ("A2", "x"), ("B2", "y")];
    assert_eq!(eval_in(&cells, "HLOOKUP(2,A1:B2,3,FALSE)"), REF);
    assert_eq!(eval_in(&cells, "HLOOKUP(2,A1:B2,1E300,FALSE)"), REF);
    assert_eq!(
        eval_in(&cells, "HLOOKUP(2,A1:B2,2,FALSE)"),
        Value::Text("y".into())
    );
}

#[test]
fn approximate_lookups_over_unsorted_cells_are_not_calculated() {
    let h = [
        ("A1", "3"),
        ("B1", "1"),
        ("C1", "2"),
        ("A2", "x"),
        ("B2", "y"),
        ("C2", "z"),
    ];
    assert_eq!(eval_in(&h, "HLOOKUP(2,A1:C2,2)"), NAME);
    assert_eq!(
        eval_in(&h, "HLOOKUP(2,A1:C2,2,FALSE)"),
        Value::Text("z".into())
    );
    let v = [("A1", "3"), ("A2", "1"), ("B1", "x"), ("B2", "y")];
    assert_eq!(eval_in(&v, "VLOOKUP(2,A1:B2,2)"), NAME);
    let sorted = [("A1", "1"), ("A2", "3"), ("B1", "x"), ("B2", "y")];
    assert_eq!(
        eval_in(&sorted, "VLOOKUP(2,A1:B2,2)"),
        Value::Text("x".into())
    );
}

#[test]
fn xlookup_options_that_are_not_reproduced_are_not_calculated() {
    let c = [("A1", "a*"), ("A2", "ab"), ("B1", "1"), ("B2", "2")];
    assert_eq!(eval_in(&c, "XLOOKUP(\"ab\",A1:A2,B1:B2,0,2)"), NAME);
    assert_eq!(eval_in(&c, "XLOOKUP(\"ab\",A1:A2,B1:B2,0,0,-1)"), NAME);
    assert_eq!(
        eval_in(&c, "XLOOKUP(\"ab\",A1:A2,B1:B2,0,0,1)"),
        Value::Num(2.0)
    );
    assert_eq!(eval_in(&c, "XLOOKUP(\"ab\",A1:A2,A1:B2)"), NAME);
}

#[test]
fn huge_date_arguments_are_numbers_out_of_range() {
    for f in [
        "EOMONTH(2.5, 1E300)",
        "EOMONTH(2.5, -1E300)",
        "DATE(2026, 1E300, 1)",
        "DATE(2026, 1, 1E300)",
    ] {
        assert_eq!(ev(f), Value::Err(CalcError::Num), "{f}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn random_formula_text_never_panics(f in "[A-Za-z0-9 ,.:()&+*/^%<>=!'\"$~?_;{}-]{0,120}") {
        let mut s = Sheet::new();
        s.set(0, 0, "5");
        s.set(0, 1, "text");
        s.set(1, 0, &format!("={f}"));
        let _ = s.get(1, 0);
    }

    #[test]
    fn random_calls_never_panic(
        name in prop::sample::select(FUNCTIONS.to_vec()),
        args in prop::collection::vec(
            prop::sample::select(vec![
                "A1", "A1:B3", "$A:$A", "\"x*\"", "\"\"", "0", "-1", "1E300", "2.5", "TRUE",
                "A1:A2", "\"~?\"", "B2", "1+", "\"<>3\"",
            ]),
            0..6,
        ),
    ) {
        let mut s = Sheet::new();
        s.set(0, 0, "5");
        s.set(0, 1, "text");
        s.set(1, 0, &format!("={name}({})", args.join(",")));
        let _ = s.get(1, 0);
    }
}

#[test]
fn long_plain_criteria_and_mismatched_lookups_are_refused() {
    let long = format!("COUNTIF(A1:A1, \"{}\")", "a".repeat(300));
    assert_eq!(eval_in(&[("A1", "a")], &long), NAME);
    let cells = [("A1", "k"), ("B1", "v"), ("C1", "w")];
    assert_eq!(eval_in(&cells, "XLOOKUP(\"k\", A1:A2, B1:C1)"), NAME);
}
