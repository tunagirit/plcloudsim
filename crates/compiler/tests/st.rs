//! End-to-end tests: Structured Text source → compiled program → PLC scans.

use std::time::Duration;

use plcloudsim_compiler::{StProgram, compile};
use plcloudsim_core::{Plc, Value};

/// Compiles `source`, starts a PLC with it and runs `scans` cycles of 10 ms.
fn run(source: &str, scans: usize) -> Plc {
    let program = StProgram::compile(source).unwrap_or_else(|errors| {
        let list: Vec<_> = errors.iter().map(ToString::to_string).collect();
        panic!("compile errors:\n{}", list.join("\n"))
    });
    let mut plc = Plc::new();
    plc.load_program(Box::new(program));
    plc.start();
    for _ in 0..scans {
        plc.scan(Duration::from_millis(10));
    }
    plc
}

fn errors(source: &str) -> Vec<String> {
    match compile(source) {
        Ok(_) => panic!("expected compile errors"),
        Err(errors) => errors.iter().map(ToString::to_string).collect(),
    }
}

fn tag(plc: &Plc, name: &str) -> Value {
    plc.tags()
        .get(name)
        .unwrap_or_else(|| panic!("no tag '{name}'"))
}

// ── Execution ───────────────────────────────────────────────────────────

#[test]
fn blink_counter() {
    let src = "
        PROGRAM Blink
        VAR
            Count : INT := 0;
            Lamp  : BOOL;
        END_VAR
            Count := Count + 1;
            IF Count >= 50 THEN
                Count := 0;
                Lamp := NOT Lamp;
            END_IF;
        END_PROGRAM";

    let plc = run(src, 49);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(false));
    assert_eq!(tag(&plc, "Count"), Value::Int(49));

    let plc = run(src, 50);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(true));
    assert_eq!(tag(&plc, "Count"), Value::Int(0));
}

#[test]
fn arithmetic_precedence() {
    let plc = run(
        "PROGRAM Main
         VAR A, B, C, D, E, F : INT; END_VAR
             A := 2 + 3 * 4;
             B := (2 + 3) * 4;
             C := -2 * 3;
             D := 10 - 4 - 3;
             E := 7 MOD 3;
             F := 7 / 2;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "A"), Value::Int(14));
    assert_eq!(tag(&plc, "B"), Value::Int(20));
    assert_eq!(tag(&plc, "C"), Value::Int(-6));
    assert_eq!(tag(&plc, "D"), Value::Int(3));
    assert_eq!(tag(&plc, "E"), Value::Int(1));
    assert_eq!(tag(&plc, "F"), Value::Int(3));
}

#[test]
fn boolean_logic_and_comparisons() {
    let plc = run(
        "PROGRAM Main
         VAR X, Y, Z, W : BOOL; END_VAR
             X := TRUE AND NOT FALSE OR FALSE;
             Y := 3 < 5 AND 5 <> 6;
             Z := TRUE XOR TRUE;
             W := TRUE & (2.5 >= 2.5);
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "X"), Value::Bool(true));
    assert_eq!(tag(&plc, "Y"), Value::Bool(true));
    assert_eq!(tag(&plc, "Z"), Value::Bool(false));
    assert_eq!(tag(&plc, "W"), Value::Bool(true));
}

#[test]
fn if_elsif_else_reacts_to_written_tags() {
    let src = "
        PROGRAM Tank
        VAR
            Level : INT := 50;
            State : INT;
        END_VAR
            IF Level > 80 THEN
                State := 3;
            ELSIF Level > 40 THEN
                State := 2;
            ELSE
                State := 1;
            END_IF;
        END_PROGRAM";

    let mut plc = run(src, 1);
    assert_eq!(tag(&plc, "State"), Value::Int(2));

    plc.tags_mut().set("Level", Value::Int(90));
    plc.scan(Duration::from_millis(10));
    assert_eq!(tag(&plc, "State"), Value::Int(3));

    plc.tags_mut().set("Level", Value::Int(10));
    plc.scan(Duration::from_millis(10));
    assert_eq!(tag(&plc, "State"), Value::Int(1));
}

#[test]
fn integer_overflow_wraps_and_division_by_zero_gives_zero() {
    let plc = run(
        "PROGRAM Main
         VAR
             X : INT := 32767;
             Zero : INT;
             Q, M : INT;
             Min : INT := -32768;
         END_VAR
             X := X + 1;
             Q := 10 / Zero;
             M := 10 MOD Zero;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "X"), Value::Int(-32768));
    assert_eq!(tag(&plc, "Q"), Value::Int(0));
    assert_eq!(tag(&plc, "M"), Value::Int(0));
    assert_eq!(tag(&plc, "Min"), Value::Int(-32768));
}

#[test]
fn widening_and_conversion_functions() {
    let plc = run(
        "PROGRAM Main
         VAR
             I : INT := 7;
             D : DINT;
             R1, R2 : REAL;
             Rounded : DINT;
         END_VAR
             D := I * 1000;           (* INT widens to DINT *)
             R1 := I / 2;             (* integer division, then widened *)
             R2 := INT_TO_REAL(I) / 2;
             Rounded := REAL_TO_DINT(2.6);
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "D"), Value::DInt(7000));
    assert_eq!(tag(&plc, "R1"), Value::Real(3.0));
    assert_eq!(tag(&plc, "R2"), Value::Real(3.5));
    assert_eq!(tag(&plc, "Rounded"), Value::DInt(3));
}

#[test]
fn identifiers_and_keywords_are_case_insensitive() {
    let plc = run(
        "program main
         var lamp : bool; end_var
             (* block comment *)
             LAMP := true; // line comment
         end_program",
        1,
    );
    // The tag keeps the spelling from the declaration.
    assert_eq!(tag(&plc, "lamp"), Value::Bool(true));
}

#[test]
fn number_literals() {
    let plc = run(
        "PROGRAM Main
         VAR H, B, U : DINT; END_VAR
             H := 16#FF;
             B := 2#1010;
             U := 1_000_000;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "H"), Value::DInt(255));
    assert_eq!(tag(&plc, "B"), Value::DInt(10));
    assert_eq!(tag(&plc, "U"), Value::DInt(1_000_000));
}

// ── Errors ──────────────────────────────────────────────────────────────

#[test]
fn unknown_variable_has_position() {
    let src = "PROGRAM Main\nVAR\n  Motor : BOOL;\nEND_VAR\n  Motr := TRUE;\nEND_PROGRAM\n";
    assert_eq!(errors(src), ["5:3: unknown variable 'Motr'"]);
}

#[test]
fn missing_semicolon() {
    let src = "PROGRAM Main\nVAR A : INT; END_VAR\n  A := 1\n  A := 2;\nEND_PROGRAM";
    assert_eq!(errors(src), ["4:3: expected ';', found 'A'"]);
}

#[test]
fn narrowing_assignment_suggests_conversion() {
    let src = "PROGRAM Main VAR D : DINT; I : INT; END_VAR I := D; END_PROGRAM";
    assert_eq!(
        errors(src),
        ["1:50: cannot assign a DINT value to 'I' of type INT (use DINT_TO_INT to convert)"]
    );
}

#[test]
fn condition_must_be_bool() {
    let src = "PROGRAM Main VAR X : INT; END_VAR IF X THEN X := 1; END_IF; END_PROGRAM";
    assert_eq!(errors(src), ["1:38: condition must be BOOL, found INT"]);
}

#[test]
fn initial_values_must_be_constants() {
    let src = "PROGRAM Main VAR A : INT; B : INT := A; END_VAR END_PROGRAM";
    assert_eq!(errors(src), ["1:38: initial values must be constants"]);
}

#[test]
fn unknown_type_and_duplicate_declaration() {
    let src = "PROGRAM Main VAR A : WORD; B : INT; b : BOOL; END_VAR END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "1:22: unknown type 'WORD'; supported types are BOOL, INT, DINT and REAL",
            "1:37: 'b' is declared more than once",
        ]
    );
}

#[test]
fn reports_several_errors_at_once() {
    let src = "PROGRAM Main
VAR A : INT; L : BOOL; END_VAR
  A := TRUE;
  L := A + 1;
  Missing := 3;
END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "3:8: cannot assign a BOOL value to 'A' of type INT",
            "4:8: cannot assign an INT value to 'L' of type BOOL",
            "5:3: unknown variable 'Missing'",
        ]
    );
}

#[test]
fn literal_out_of_range() {
    let src = "PROGRAM Main VAR D : DINT; END_VAR D := 3000000000; END_PROGRAM";
    assert_eq!(
        errors(src),
        ["1:41: integer 3000000000 is out of range for DINT"]
    );
}
