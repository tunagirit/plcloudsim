//! Tests for control flow, POUs, standard function blocks, data types and
//! Siemens SCL syntax.

use std::time::Duration;

use plcloudsim_compiler::{StProgram, compile};
use plcloudsim_core::{Plc, PlcState, Value};

fn load(source: &str) -> Plc {
    let program = StProgram::compile(source).unwrap_or_else(|errors| {
        let list: Vec<_> = errors.iter().map(ToString::to_string).collect();
        panic!("compile errors:\n{}", list.join("\n"))
    });
    let mut plc = Plc::new();
    plc.load_program(Box::new(program));
    plc.start();
    plc
}

fn scans(plc: &mut Plc, n: usize) {
    for _ in 0..n {
        plc.scan(Duration::from_millis(10));
    }
}

fn run(source: &str, n: usize) -> Plc {
    let mut plc = load(source);
    scans(&mut plc, n);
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
        .cloned()
        .unwrap_or_else(|| panic!("no tag '{name}'"))
}

fn set(plc: &mut Plc, name: &str, value: Value) {
    plc.tags_mut().set(name, value);
}

// ── Control flow ────────────────────────────────────────────────────────

#[test]
fn case_with_ranges_lists_and_else() {
    let src = "
        PROGRAM Main
        VAR Sel : INT; Out : INT; END_VAR
            CASE Sel OF
                1: Out := 10;
                2, 3: Out := 20;
                4..9: Out := 30;
            ELSE
                Out := -1;
            END_CASE;
        END_PROGRAM";
    let mut plc = load(src);
    for (sel, expected) in [(1, 10), (3, 20), (7, 30), (42, -1)] {
        set(&mut plc, "Sel", Value::Int(sel));
        scans(&mut plc, 1);
        assert_eq!(tag(&plc, "Out"), Value::Int(expected), "Sel = {sel}");
    }
}

#[test]
fn loops_exit_continue_and_return() {
    let plc = run(
        "PROGRAM Main
         VAR I, Sum, Evens, W, R, Down : INT; Early : BOOL; END_VAR
             Sum := 0;
             FOR I := 1 TO 10 DO
                 Sum := Sum + I;
             END_FOR;
             Evens := 0;
             FOR I := 1 TO 100 BY 1 DO
                 IF I MOD 2 = 1 THEN CONTINUE; END_IF;
                 IF I > 10 THEN EXIT; END_IF;
                 Evens := Evens + I;
             END_FOR;
             Down := 0;
             FOR I := 10 TO 1 BY -3 DO
                 Down := Down + 1;
             END_FOR;
             W := 1;
             WHILE W < 1000 DO W := W * 2; END_WHILE;
             R := 0;
             REPEAT R := R + 5; UNTIL R >= 12 END_REPEAT;
             Early := TRUE;
             RETURN;
             Early := FALSE;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "Sum"), Value::Int(55));
    assert_eq!(tag(&plc, "Evens"), Value::Int(30));
    assert_eq!(tag(&plc, "Down"), Value::Int(4));
    assert_eq!(tag(&plc, "W"), Value::Int(1024));
    assert_eq!(tag(&plc, "R"), Value::Int(15));
    assert_eq!(tag(&plc, "Early"), Value::Bool(true));
}

#[test]
fn endless_loop_trips_the_watchdog() {
    let mut plc = run(
        "PROGRAM Main VAR X : BOOL; END_VAR WHILE TRUE DO X := NOT X; END_WHILE; END_PROGRAM",
        1,
    );
    assert_eq!(plc.state(), PlcState::Fault);
    assert!(plc.fault().expect("fault").contains("watchdog"));
    // FAULT stops scanning until the PLC is restarted.
    let count = plc.scan_count();
    scans(&mut plc, 3);
    assert_eq!(plc.scan_count(), count);
}

#[test]
fn array_index_out_of_bounds_faults() {
    let plc = run(
        "PROGRAM Main VAR A : ARRAY[0..4] OF INT; I : INT; END_VAR
             FOR I := 0 TO 5 DO A[I] := I; END_FOR;
         END_PROGRAM",
        1,
    );
    assert_eq!(plc.state(), PlcState::Fault);
    assert_eq!(plc.fault(), Some("array index 5 is out of bounds 0..4"));
}

// ── Functions and function blocks ───────────────────────────────────────

#[test]
fn user_functions_and_recursion() {
    let plc = run(
        "FUNCTION Square : DINT
         VAR_INPUT X : DINT; END_VAR
             Square := X * X;
         END_FUNCTION

         FUNCTION Fact : DINT
         VAR_INPUT N : DINT; END_VAR
             IF N <= 1 THEN Fact := 1; RETURN; END_IF;
             Fact := N * Fact(N - 1);
         END_FUNCTION

         FUNCTION Split
         VAR_INPUT V : INT; END_VAR
         VAR_OUTPUT Hi, Lo : INT; END_VAR
             Hi := V / 100;
             Lo := V MOD 100;
         END_FUNCTION

         PROGRAM Main
         VAR A, B, C : DINT; H, L : INT; END_VAR
             A := Square(7);
             B := Square(X := 3) + 1;
             C := Fact(10);
             Split(V := 1234, Hi => H, Lo => L);
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "A"), Value::DInt(49));
    assert_eq!(tag(&plc, "B"), Value::DInt(10));
    assert_eq!(tag(&plc, "C"), Value::DInt(3_628_800));
    assert_eq!(tag(&plc, "H"), Value::Int(12));
    assert_eq!(tag(&plc, "L"), Value::Int(34));
}

#[test]
fn function_block_instances_keep_their_state() {
    let src = "
        FUNCTION_BLOCK Accumulator
        VAR_INPUT Add : INT; END_VAR
        VAR_OUTPUT Total : INT; END_VAR
        VAR Calls : INT; END_VAR
            Calls := Calls + 1;
            Total := Total + Add;
        END_FUNCTION_BLOCK

        PROGRAM Main
        VAR A, B : Accumulator; T : INT; END_VAR
            A(Add := 1);
            B(Add := 10, Total => T);
        END_PROGRAM";
    let plc = run(src, 3);
    assert_eq!(tag(&plc, "A.Total"), Value::Int(3));
    assert_eq!(tag(&plc, "B.Total"), Value::Int(30));
    assert_eq!(tag(&plc, "T"), Value::Int(30));
    assert_eq!(tag(&plc, "A.Add"), Value::Int(1));
    // Internal variables are tags too, so they can be monitored.
    assert_eq!(tag(&plc, "A.Calls"), Value::Int(3));
}

#[test]
fn fb_internals_are_private() {
    let src = "
        FUNCTION_BLOCK Fb
        VAR_OUTPUT Q : BOOL; END_VAR
        VAR Hidden : INT; END_VAR
        END_FUNCTION_BLOCK
        PROGRAM Main
        VAR I : Fb; X : INT; END_VAR
            X := I.Hidden;
            I.Q := TRUE;
        END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "8:20: 'Hidden' is internal to Fb; only its inputs and outputs can be used from outside",
            "9:13: 'I.Q' is an output and can only be read",
        ]
    );
}

// ── Standard function blocks ────────────────────────────────────────────

#[test]
fn ton_delays_switching_on() {
    let src = "
        PROGRAM Main
        VAR Start : BOOL; T1 : TON; Lamp : BOOL; Elapsed : TIME; END_VAR
            T1(IN := Start, PT := T#100ms, Q => Lamp, ET => Elapsed);
        END_PROGRAM";
    let mut plc = load(src);
    scans(&mut plc, 5);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(false));

    set(&mut plc, "Start", Value::Bool(true));
    scans(&mut plc, 5);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(false));
    assert_eq!(tag(&plc, "Elapsed"), Value::Time(40));
    scans(&mut plc, 6);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(true));
    assert_eq!(tag(&plc, "T1.ET"), Value::Time(100));

    set(&mut plc, "Start", Value::Bool(false));
    scans(&mut plc, 1);
    assert_eq!(tag(&plc, "Lamp"), Value::Bool(false));
    assert_eq!(tag(&plc, "Elapsed"), Value::Time(0));
}

#[test]
fn tof_and_tp() {
    let src = "
        PROGRAM Main
        VAR In : BOOL; Off : TOF; Pulse : TP; END_VAR
            Off(IN := In, PT := T#50ms);
            Pulse(IN := In, PT := T#30ms);
        END_PROGRAM";
    let mut plc = load(src);
    set(&mut plc, "In", Value::Bool(true));
    scans(&mut plc, 1);
    assert_eq!(tag(&plc, "Off.Q"), Value::Bool(true));
    assert_eq!(tag(&plc, "Pulse.Q"), Value::Bool(true));
    scans(&mut plc, 4);
    assert_eq!(
        tag(&plc, "Pulse.Q"),
        Value::Bool(false),
        "pulse ends after PT"
    );

    set(&mut plc, "In", Value::Bool(false));
    scans(&mut plc, 3);
    assert_eq!(tag(&plc, "Off.Q"), Value::Bool(true), "still delaying");
    scans(&mut plc, 4);
    assert_eq!(tag(&plc, "Off.Q"), Value::Bool(false));
    assert_eq!(tag(&plc, "Pulse.ET"), Value::Time(0));
}

#[test]
fn counters_and_edges() {
    let src = "
        PROGRAM Main
        VAR
            Pulse, Reset : BOOL;
            Up : CTU; Down : CTD; Both : CTUD;
            Rise : R_TRIG; Fall : F_TRIG;
            Rises, Falls : INT;
            Latch : SR; Lock : RS;
        END_VAR
            Up(CU := Pulse, R := Reset, PV := 3);
            Down(CD := Pulse, LD := Reset, PV := 2);
            Both(CU := Pulse, CD := FALSE, R := Reset, PV := 2);
            Rise(CLK := Pulse);
            Fall(CLK := Pulse);
            IF Rise.Q THEN Rises := Rises + 1; END_IF;
            IF Fall.Q THEN Falls := Falls + 1; END_IF;
            Latch(S1 := Pulse, R := Reset);
            Lock(S := Pulse, R1 := Reset);
        END_PROGRAM";
    let mut plc = load(src);
    set(&mut plc, "Reset", Value::Bool(true));
    scans(&mut plc, 1);
    set(&mut plc, "Reset", Value::Bool(false));
    assert_eq!(tag(&plc, "Down.CV"), Value::Int(2));

    for _ in 0..3 {
        set(&mut plc, "Pulse", Value::Bool(true));
        scans(&mut plc, 2);
        set(&mut plc, "Pulse", Value::Bool(false));
        scans(&mut plc, 2);
    }
    assert_eq!(tag(&plc, "Up.CV"), Value::Int(3));
    assert_eq!(tag(&plc, "Up.Q"), Value::Bool(true));
    assert_eq!(tag(&plc, "Down.CV"), Value::Int(-1));
    assert_eq!(tag(&plc, "Down.Q"), Value::Bool(true));
    assert_eq!(tag(&plc, "Both.CV"), Value::Int(3));
    assert_eq!(tag(&plc, "Both.QU"), Value::Bool(true));
    assert_eq!(tag(&plc, "Rises"), Value::Int(3));
    assert_eq!(tag(&plc, "Falls"), Value::Int(3));
    assert_eq!(tag(&plc, "Latch.Q1"), Value::Bool(true));

    // Set and reset together: SR keeps set, RS resets.
    set(&mut plc, "Pulse", Value::Bool(true));
    set(&mut plc, "Reset", Value::Bool(true));
    scans(&mut plc, 1);
    assert_eq!(tag(&plc, "Latch.Q1"), Value::Bool(true));
    assert_eq!(tag(&plc, "Lock.Q1"), Value::Bool(false));
    assert_eq!(tag(&plc, "Up.CV"), Value::Int(0));
}

// ── Data types ──────────────────────────────────────────────────────────

#[test]
fn elementary_types_and_typed_literals() {
    let plc = run(
        "PROGRAM Main
         VAR
             S : SINT := -5; U : USINT := 200; UI : UINT; UD : UDINT;
             L : LINT; UL : ULINT; LR : LREAL;
             B : BYTE := 16#0F; W : WORD; DW : DWORD; LW : LWORD;
             T : TIME; Str : STRING; Short : STRING[3];
             X : INT;
         END_VAR
             UI := 65535;
             UD := UINT#10 * 3;
             L := 9_000_000_000;
             UL := 18446744073709551615;
             LR := 1.0 / 3.0;
             W := WORD#16#F0F0;
             DW := 16#12345678;
             LW := LWORD#1;
             T := T#1h2m3s4ms;
             Str := 'It$'s $'ok$'$N';
             Short := 'abcdef';
             X := INT#-7;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "S"), Value::SInt(-5));
    assert_eq!(tag(&plc, "U"), Value::USInt(200));
    assert_eq!(tag(&plc, "UI"), Value::UInt(65535));
    assert_eq!(tag(&plc, "UD"), Value::UDInt(30));
    assert_eq!(tag(&plc, "L"), Value::LInt(9_000_000_000));
    assert_eq!(tag(&plc, "UL"), Value::ULInt(u64::MAX));
    assert_eq!(tag(&plc, "B"), Value::Byte(15));
    assert_eq!(tag(&plc, "W"), Value::Word(0xF0F0));
    assert_eq!(tag(&plc, "DW"), Value::DWord(0x1234_5678));
    assert_eq!(tag(&plc, "LW"), Value::LWord(1));
    assert_eq!(tag(&plc, "T"), Value::Time(3_723_004));
    assert_eq!(tag(&plc, "Str"), Value::String("It's 'ok'\n".into()));
    assert_eq!(tag(&plc, "Short"), Value::String("abc".into()));
    assert_eq!(tag(&plc, "X"), Value::Int(-7));
    let Value::LReal(lr) = tag(&plc, "LR") else {
        panic!("LR is not LREAL")
    };
    assert!(
        (lr - 1.0 / 3.0).abs() < 1e-15,
        "LREAL keeps double precision"
    );
}

#[test]
fn bitwise_operators_and_shifts() {
    let plc = run(
        "PROGRAM Main
         VAR A, O, X, N, Sl, Sr, Rl : BYTE; W : WORD; END_VAR
             A := 16#F0 AND 16#3C;
             O := 16#F0 OR 16#0F;
             X := 16#FF XOR 16#0F;
             N := NOT BYTE#16#0F;
             Sl := SHL(BYTE#1, 3);
             Sr := SHR(BYTE#16#80, 7);
             Rl := ROL(BYTE#16#81, 1);
             W := BYTE#16#01 OR WORD#16#0100;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "A"), Value::Byte(0x30));
    assert_eq!(tag(&plc, "O"), Value::Byte(0xFF));
    assert_eq!(tag(&plc, "X"), Value::Byte(0xF0));
    assert_eq!(tag(&plc, "N"), Value::Byte(0xF0));
    assert_eq!(tag(&plc, "Sl"), Value::Byte(8));
    assert_eq!(tag(&plc, "Sr"), Value::Byte(1));
    assert_eq!(tag(&plc, "Rl"), Value::Byte(0x03));
    assert_eq!(tag(&plc, "W"), Value::Word(0x0101));
}

#[test]
fn math_and_selection_functions() {
    let plc = run(
        "PROGRAM Main
         VAR
             A, Mn, Mx, Li, Se, Mu : INT;
             P, Q, E : REAL;
             Tr : DINT;
         END_VAR
             A := ABS(-5);
             Mn := MIN(4, -2, 9);
             Mx := MAX(4, -2, 9);
             Li := LIMIT(0, 150, 100);
             Se := SEL(TRUE, 1, 2);
             Mu := MUX(2, 10, 20, 30);
             P := 2.0 ** 10;
             Q := SQRT(16.0);
             E := EXPT(2.0, 0.5) * EXPT(2.0, 0.5);
             Tr := TRUNC(-2.7);
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "A"), Value::Int(5));
    assert_eq!(tag(&plc, "Mn"), Value::Int(-2));
    assert_eq!(tag(&plc, "Mx"), Value::Int(9));
    assert_eq!(tag(&plc, "Li"), Value::Int(100));
    assert_eq!(tag(&plc, "Se"), Value::Int(2));
    assert_eq!(tag(&plc, "Mu"), Value::Int(30));
    assert_eq!(tag(&plc, "P"), Value::Real(1024.0));
    assert_eq!(tag(&plc, "Q"), Value::Real(4.0));
    assert_eq!(tag(&plc, "Tr"), Value::DInt(-2));
    let Value::Real(e) = tag(&plc, "E") else {
        panic!()
    };
    assert!((e - 2.0).abs() < 1e-5);
}

#[test]
fn string_functions() {
    let plc = run(
        "PROGRAM Main
         VAR S, L, R, M, C, I, D, Rp : STRING; N, F : INT; END_VAR
             S := 'Hello World';
             N := LEN(S);
             L := LEFT(S, 5);
             R := RIGHT(S, 5);
             M := MID(S, 3, 2);
             C := CONCAT(L, ', ', R, '!');
             F := FIND(S, 'World');
             I := INSERT('ac', 'b', 1);
             D := DELETE(S, 6, 6);
             Rp := REPLACE(S, 'There', 5, 7);
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "N"), Value::Int(11));
    assert_eq!(tag(&plc, "L"), Value::String("Hello".into()));
    assert_eq!(tag(&plc, "R"), Value::String("World".into()));
    assert_eq!(tag(&plc, "M"), Value::String("ell".into()));
    assert_eq!(tag(&plc, "C"), Value::String("Hello, World!".into()));
    assert_eq!(tag(&plc, "F"), Value::Int(7));
    assert_eq!(tag(&plc, "I"), Value::String("abc".into()));
    assert_eq!(tag(&plc, "D"), Value::String("Hello".into()));
    assert_eq!(tag(&plc, "Rp"), Value::String("Hello There".into()));
}

#[test]
fn time_arithmetic_and_conversions() {
    let plc = run(
        "PROGRAM Main
         VAR A, B, C : TIME; Ms : DINT; Txt : STRING; Back : INT; R : REAL; END_VAR
             A := T#1s + T#500ms;
             B := A * 2;
             C := B / 4;
             Ms := TIME_TO_DINT(C);
             Txt := INT_TO_STRING(-42);
             Back := STRING_TO_INT('123');
             R := DINT_TO_REAL(Ms) / 1000.0;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "A"), Value::Time(1500));
    assert_eq!(tag(&plc, "B"), Value::Time(3000));
    assert_eq!(tag(&plc, "C"), Value::Time(750));
    assert_eq!(tag(&plc, "Ms"), Value::DInt(750));
    assert_eq!(tag(&plc, "Txt"), Value::String("-42".into()));
    assert_eq!(tag(&plc, "Back"), Value::Int(123));
    assert_eq!(tag(&plc, "R"), Value::Real(0.75));
}

#[test]
fn arrays_structs_and_user_types() {
    let plc = run(
        "TYPE
             Color : (Red, Green := 5, Blue);
             Point : STRUCT X : INT; Y : INT := 7; END_STRUCT;
             Row : ARRAY[1..3] OF INT;
             Shape : STRUCT
                 Corners : ARRAY[0..1] OF Point;
                 Fill : Color := Blue;
             END_STRUCT;
         END_TYPE

         PROGRAM Main
         VAR
             Buf : Row := [10, 2(20)];
             Grid : ARRAY[1..2, 1..3] OF INT;
             P : Point := (X := 3);
             Q : Point;
             S : Shape;
             C : Color;
             Code : DINT;
             I, J, Sum : INT;
         END_VAR
             FOR I := 1 TO 2 DO
                 FOR J := 1 TO 3 DO
                     Grid[I, J] := I * 10 + J;
                 END_FOR;
             END_FOR;
             Sum := Buf[1] + Buf[2] + Buf[3];
             Q := P;
             Q.X := Q.X + 1;
             S.Corners[1].Y := 99;
             C := Color#Green;
             IF C = Green THEN Code := 1; END_IF;
             CASE S.Fill OF
                 Red: Code := Code + 10;
                 Blue: Code := Code + 20;
             END_CASE;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "Sum"), Value::Int(50));
    assert_eq!(tag(&plc, "Grid[2,3]"), Value::Int(23));
    assert_eq!(tag(&plc, "Grid[1,1]"), Value::Int(11));
    assert_eq!(tag(&plc, "P.X"), Value::Int(3));
    assert_eq!(tag(&plc, "P.Y"), Value::Int(7));
    assert_eq!(tag(&plc, "Q.X"), Value::Int(4));
    assert_eq!(tag(&plc, "S.Corners[1].Y"), Value::Int(99));
    assert_eq!(tag(&plc, "S.Corners[0].Y"), Value::Int(7));
    // Enumerations are DINT tags holding the value's number.
    assert_eq!(tag(&plc, "C"), Value::DInt(5));
    assert_eq!(tag(&plc, "Code"), Value::DInt(21));
}

#[test]
fn constants_and_globals() {
    let plc = run(
        "VAR_GLOBAL CONSTANT
             Size : INT := 4;
             Limit : INT := Size * 10;
         END_VAR
         VAR_GLOBAL
             Shared : INT;
         END_VAR

         FUNCTION_BLOCK Bump
             Shared := Shared + 1;
         END_FUNCTION_BLOCK

         PROGRAM Main
         VAR B : Bump; Data : ARRAY[1..Size] OF INT; L : INT; END_VAR
             B();
             B();
             Data[Size] := Limit;
             L := Limit;
         END_PROGRAM",
        1,
    );
    assert_eq!(tag(&plc, "Shared"), Value::Int(2));
    assert_eq!(tag(&plc, "Data[4]"), Value::Int(40));
    assert_eq!(tag(&plc, "L"), Value::Int(40));
}

#[test]
fn retain_survives_restart() {
    let mut plc = run(
        "PROGRAM Main
         VAR RETAIN Kept : INT; END_VAR
         VAR Lost : INT; END_VAR
             Kept := Kept + 1;
             Lost := Lost + 1;
         END_PROGRAM",
        3,
    );
    plc.stop();
    plc.start();
    scans(&mut plc, 1);
    assert_eq!(tag(&plc, "Kept"), Value::Int(4));
    assert_eq!(tag(&plc, "Lost"), Value::Int(1));
}

#[test]
fn siemens_scl_syntax() {
    let plc = run(
        r#"VAR_GLOBAL
             "Motor_Data" : STRUCT Speed : INT; Running : BOOL; END_STRUCT;
         END_VAR

         FUNCTION_BLOCK "Ramp"
         { S7_Optimized_Access := 'TRUE' }
         VAR_INPUT
             Target : INT;
         END_VAR
         VAR_OUTPUT
             Value : INT;
         END_VAR
         BEGIN
             REGION Ramp up
                 IF #Value < #Target THEN
                     #Value := #Value + 1;
                 END_IF;
             END_REGION
         END_FUNCTION_BLOCK

         PROGRAM Main
         VAR "Ramp_1" : "Ramp"; END_VAR
         BEGIN
             "Ramp_1"(Target := 3);
             "Motor_Data".Speed := "Ramp_1".Value;
             "Motor_Data".Running := "Motor_Data".Speed > 0;
         END_PROGRAM"#,
        5,
    );
    assert_eq!(tag(&plc, "Motor_Data.Speed"), Value::Int(3));
    assert_eq!(tag(&plc, "Motor_Data.Running"), Value::Bool(true));
}

// ── Errors ──────────────────────────────────────────────────────────────

#[test]
fn type_errors_in_new_constructs() {
    let src = "PROGRAM Main
VAR A : ARRAY[1..3] OF INT; R : REAL; T : TIME; W : WORD; S : STRING; END_VAR
  A[4] := 1;
  R := R MOD 2.0;
  T := T + 5;
  W := W + 1;
  S := S + 'x';
  EXIT;
END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "3:5: index 4 is out of bounds 1..3",
            "4:8: MOD needs integer operands, found REAL",
            "5:8: TIME values can be added to or subtracted from TIME, and multiplied or divided by a number",
            "6:8: '+' needs numeric operands, found WORD and WORD",
            "7:8: '+' needs numeric operands, found STRING and STRING",
            "8:3: EXIT can only be used inside a loop",
        ]
    );
}

#[test]
fn case_label_errors() {
    let src = "PROGRAM Main
VAR X, Y : INT; END_VAR
  CASE X OF
    1..5: Y := 1;
    3: Y := 2;
    Y: Y := 3;
  END_CASE;
END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "5:5: case value 3 is already used",
            "6:5: case labels must be constants",
        ]
    );
}

#[test]
fn call_errors() {
    let src = "FUNCTION Add : INT
VAR_INPUT A, B : INT; END_VAR
  Add := A + B;
END_FUNCTION
PROGRAM Main
VAR X : INT; T : TON; END_VAR
  X := Add(1);
  X := Add(A := 1, C := 2);
  T(IN := 1);
  X := Nope(3);
END_PROGRAM";
    assert_eq!(
        errors(src),
        [
            "7:8: Add takes 2 argument(s), found 1",
            "8:20: Add has no parameter 'C'",
            "9:11: cannot assign an INT value to parameter 'IN' of TON of type BOOL",
            "10:8: unknown function 'Nope'",
        ]
    );
}

#[test]
fn program_count_and_duplicates() {
    assert_eq!(
        errors("FUNCTION_BLOCK Fb END_FUNCTION_BLOCK"),
        ["1:1: no PROGRAM found; write PROGRAM Main ... END_PROGRAM"]
    );
    assert_eq!(
        errors("FUNCTION_BLOCK TON END_FUNCTION_BLOCK PROGRAM Main END_PROGRAM"),
        ["1:16: 'TON' is already defined"]
    );
    assert_eq!(
        errors("PROGRAM A END_PROGRAM PROGRAM B END_PROGRAM"),
        ["1:31: only one PROGRAM is supported for now"]
    );
}

#[test]
fn self_containing_types_are_rejected() {
    assert_eq!(
        errors(
            "TYPE Node : STRUCT Next : Node; END_STRUCT; END_TYPE
             PROGRAM Main END_PROGRAM"
        ),
        ["1:27: type 'Node' refers to itself"]
    );
}

#[test]
fn half_typed_code_never_panics() {
    // Editors compile while the user is typing, so every prefix must give
    // diagnostics instead of a crash.
    let src = r#"TYPE Mode : (Idle, Run := 3); P : STRUCT X : INT; A : ARRAY[1..2] OF REAL; END_STRUCT; END_TYPE
VAR_GLOBAL CONSTANT N : INT := 2; END_VAR
FUNCTION F : INT VAR_INPUT A : INT; END_VAR VAR_OUTPUT B : INT; END_VAR F := REAL_TO_INT(INT_TO_REAL(A) ** 2); B := -A; END_FUNCTION
FUNCTION_BLOCK Fb VAR_INPUT I : BOOL; END_VAR VAR_OUTPUT Q : BOOL; END_VAR VAR T : TON; END_VAR
  T(IN := I, PT := T#1s, Q => Q);
END_FUNCTION_BLOCK
PROGRAM Main
VAR M : Mode := Mode#Run; Pt : P := (X := 1, A := [2(1.5)]); K : ARRAY[0..N] OF Fb; I : INT; S : STRING[8]; END_VAR
  FOR I := 0 TO N BY 1 DO K[I](I := I MOD 2 = 0); END_FOR;
  CASE M OF Idle: S := CONCAT('a', "x"); Run, 4..5: I := F(1); ELSE ; END_CASE;
  WHILE I < 3 DO I := I + 1; IF I = 2 THEN CONTINUE; END_IF; END_WHILE;
  REPEAT I := I - 1; UNTIL I <= 0 END_REPEAT;
  #I := MUX(1, 2, 3) + LIMIT(0, Pt.X, 9) + WORD_TO_INT(SHL(WORD#1, 2) AND 16#FF);
  REGION Scaling
  Pt.A[1] := SQRT(Pt.A[2]); END_REGION
END_PROGRAM"#;
    let mut ends: Vec<usize> = src.char_indices().map(|(i, _)| i).collect();
    ends.push(src.len());
    for end in ends {
        let _ = compile(&src[..end]);
    }
    // The complete program has exactly these mistakes.
    assert_eq!(
        errors(src),
        [
            "10:36: unknown variable 'x'",
            "10:47: case label must match the selector type (Mode), found an INT",
            "10:50: case label must match the selector type (Mode), found an INT",
        ]
    );
}

#[test]
fn examples_compile() {
    for (name, src) in [
        ("blink.st", include_str!("../../../examples/blink.st")),
        ("tank.st", include_str!("../../../examples/tank.st")),
        (
            "traffic_light.st",
            include_str!("../../../examples/traffic_light.st"),
        ),
    ] {
        if let Err(errors) = compile(src) {
            let list: Vec<_> = errors.iter().map(ToString::to_string).collect();
            panic!("{name}:\n{}", list.join("\n"));
        }
    }
}
