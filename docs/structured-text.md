# 📝 Structured Text Support

PLCloudSim compiles IEC 61131-3 **Structured Text** (ST, called SCL by Siemens). The compiler lives in [`crates/compiler`](../crates/compiler) and is shared by the native simulator and the WebAssembly build, so the editor and the simulator always agree on what is valid.

> 🇹🇷 **Türkçe özet:** PLCloudSim, IEC 61131-3 Structured Text (Siemens'te SCL) dilini derler. Desteklenenler: `PROGRAM`, `FUNCTION`, `FUNCTION_BLOCK` ve instance'lar; `VAR`, `VAR_INPUT`, `VAR_OUTPUT`, `VAR_TEMP`, `VAR_GLOBAL`, `CONSTANT`, `RETAIN`; tüm temel tipler (BOOL, SINT…ULINT, BYTE…LWORD, REAL, LREAL, TIME, STRING), diziler, `STRUCT`, enum'lar ve `TYPE` ile kullanıcı tipleri; `IF`, `CASE`, `FOR`, `WHILE`, `REPEAT`, `EXIT`, `CONTINUE`, `RETURN`; standart bloklar TON, TOF, TP, CTU, CTD, CTUD, R_TRIG, F_TRIG, SR, RS; matematik, seçim, bit kaydırma ve metin fonksiyonları; `INT#5`, `T#1s500ms` gibi tipli sabitler; Siemens `#yerel`, `"tırnaklı"` isimler, `REGION` ve `BEGIN`. Anahtar kelimeler ve isimler büyük/küçük harfe duyarlı değildir. Derleme hataları satır ve sütun bilgisiyle hepsi birden raporlanır. Çalışma sırasında dizi sınırı aşılırsa, döngü bitmezse veya özyineleme çok derinleşirse PLC **FAULT** durumuna geçer.

## Example

```iecst
TYPE
    Phase : (Green, Yellow, Red);
END_TYPE

PROGRAM TrafficLight
VAR
    State : Phase := Green;
    Timer : TON;
    Lamp_Red, Lamp_Green : BOOL;
END_VAR
    Timer(IN := TRUE, PT := T#2s);
    IF Timer.Q THEN
        Timer(IN := FALSE);
        CASE State OF
            Green:  State := Yellow;
            Yellow: State := Red;
            Red:    State := Green;
        END_CASE;
    END_IF;
    Lamp_Red   := State = Red;
    Lamp_Green := State = Green;
END_PROGRAM
```

More in [`examples/`](../examples): [`blink.st`](../examples/blink.st), [`tank.st`](../examples/tank.st), [`traffic_light.st`](../examples/traffic_light.st).

## Program organization units

| Unit | Notes |
|---|---|
| `PROGRAM` | Exactly one per source. Runs once per scan. |
| `FUNCTION Name : Type` | No memory between calls. The result is assigned to the function name. Write `: VOID` or no type for a function without a result. Recursion is allowed (depth limit 256). |
| `FUNCTION_BLOCK` | Has memory. Declare instances as variables (`Motor1 : MotorCtrl;`) and call them as a statement. |
| `TYPE ... END_TYPE` | Structures, enumerations, arrays and aliases |
| `VAR_GLOBAL ... END_VAR` | Outside of any unit, visible everywhere |

Calls:

```iecst
Result := Add(1, 2);                     (* positional: all inputs in order *)
Result := Add(A := 1, B := 2);           (* named *)
Split(V := 1234, Hi => H, Lo => L);      (* outputs with => *)
T1(IN := Start, PT := T#5s, Q => Lamp);  (* function blocks: named arguments only *)
X := T1.ET;                              (* read an instance output *)
T1.PT := T#3s;                           (* write an instance input *)
```

Inputs not passed in a function block call keep their previous value. The internal `VAR` variables of a function block cannot be used from outside (they are still visible as tags for monitoring).

## Variables

| Block | Meaning |
|---|---|
| `VAR` | Keeps its value between scans (in a function: reset on every call) |
| `VAR_INPUT`, `VAR_OUTPUT` | Parameters of functions and function blocks |
| `VAR_TEMP` | Reset at the start of every scan / call |
| `VAR CONSTANT` | Compile-time constants, usable in array bounds and CASE labels |
| `VAR RETAIN` | Keeps its value when the PLC is restarted (STOP → RUN) |
| `VAR_GLOBAL [CONSTANT \| RETAIN]` | Global variables and constants |

Declarations: `A : INT;`, `A, B : INT;`, initial values `A : INT := 5;`, `Buf : ARRAY[1..5] OF INT := [1, 2, 3(0)];` (`3(0)` repeats `0` three times), `P : Point := (X := 1, Y := 2);`. Initial values must be constants.

## Data types

| Type | Range / notes |
|---|---|
| `BOOL` | `TRUE` / `FALSE` |
| `SINT`, `INT`, `DINT`, `LINT` | 8, 16, 32, 64 bit signed |
| `USINT`, `UINT`, `UDINT`, `ULINT` | 8, 16, 32, 64 bit unsigned |
| `BYTE`, `WORD`, `DWORD`, `LWORD` | 8, 16, 32, 64 bit strings, for bit operations |
| `REAL`, `LREAL` | IEEE 754 single / double precision |
| `TIME` | Millisecond resolution: `T#1h2m3s4ms`, `TIME#-5s`, `T#1.5s`, `T#1d` |
| `STRING`, `STRING[n]` | Default length 254. Longer values are cut off. |
| `ARRAY[lo..hi, ...] OF T` | Any element type, several dimensions, constant bounds (may be negative) |
| `STRUCT ... END_STRUCT` | Fields may have initial values and may nest |
| `(A, B := 5, C)` | Enumeration. Values are written `C` or `Color#C`. |

User-defined types:

```iecst
TYPE
    Color : (Red, Green, Blue);
    Point : STRUCT
        X : REAL;
        Y : REAL := 1.0;
    END_STRUCT;
    Path  : ARRAY[1..10] OF Point;
    Speed : INT;                 (* alias *)
END_TYPE
```

Whole arrays, structures and instances can be assigned to a variable of the same type (`P2 := P1;`).

## Statements

| Statement | Notes |
|---|---|
| `:=` | Assignment |
| `IF ... ELSIF ... ELSE ... END_IF` | |
| `CASE x OF 1: ... 2, 3: ... 4..9: ... ELSE ... END_CASE` | Integer, bit string or enumeration selector. Labels must be constants and must not overlap. |
| `FOR i := a TO b [BY s] DO ... END_FOR` | Integer control variable. The end and step are evaluated once. |
| `WHILE c DO ... END_WHILE` | |
| `REPEAT ... UNTIL c END_REPEAT` | |
| `EXIT`, `CONTINUE` | Leave the innermost loop / skip to its next iteration |
| `RETURN` | Leave the current function, function block or program |

## Operators

From strongest to weakest binding:

| Operator | Notes |
|---|---|
| `( )`, calls, `.member`, `[index]` | |
| `**` | Power. The base must be REAL or LREAL. |
| `-` (unary), `NOT` | |
| `*`, `/`, `MOD` | Integer `/` truncates. `MOD` needs integers. |
| `+`, `-` | Also TIME + TIME and TIME − TIME |
| `<`, `>`, `<=`, `>=` | Numbers, TIME, strings, bit strings |
| `=`, `<>` | |
| `AND`, `&` | On BOOL, or bitwise on BYTE / WORD / DWORD / LWORD |
| `XOR` | Same |
| `OR` | Same |

TIME can be multiplied or divided by a number: `T#1s * 2.5`.

## Literals

| Kind | Examples |
|---|---|
| Integer | `42`, `1_000`, `16#FF`, `2#1010`, `8#17` |
| Real | `1.5`, `2.0E3`, `1.0E-3` |
| Typed | `INT#5`, `BYTE#16#0F`, `REAL#1`, `BOOL#1`, `Color#Red` |
| Time | `T#5s`, `TIME#1h30m`, `T#250ms`, `T#1.5s` |
| String | `'Hello'`, escapes `$'` (quote), `$$`, `$N` (new line), `$T` (tab), `$R`, `$0D` (hex code) |

Untyped literals adopt the type of their context: in `Speed := Speed + 1` with `Speed : REAL`, the `1` is a REAL. A literal that does not fit is an error (`B : BYTE := 300`).

## Functions

| Group | Functions |
|---|---|
| Math | `ABS`, `SQRT`, `LN`, `LOG`, `EXP`, `EXPT`, `SIN`, `COS`, `TAN`, `ASIN`, `ACOS`, `ATAN`, `TRUNC` |
| Selection | `MIN(a, b, ...)`, `MAX(a, b, ...)`, `LIMIT(min, x, max)`, `SEL(g, in0, in1)`, `MUX(k, in0, in1, ...)` |
| Bit shift | `SHL`, `SHR`, `ROL`, `ROR` (on BYTE, WORD, DWORD, LWORD) |
| String | `LEN`, `LEFT(s, n)`, `RIGHT(s, n)`, `MID(s, n, pos)`, `CONCAT(a, b, ...)`, `FIND(s, part)`, `INSERT(s, part, pos)`, `DELETE(s, n, pos)`, `REPLACE(s, part, n, pos)` |
| Conversion | `<FROM>_TO_<TO>(x)` between any two elementary types, e.g. `INT_TO_REAL`, `REAL_TO_DINT`, `TIME_TO_DINT`, `INT_TO_STRING`, `STRING_TO_INT`, `WORD_TO_INT`; or `TO_<TO>(x)` |

String positions start at 1, as in IEC 61131-3.

## Standard function blocks

They are written in Structured Text ([`stdlib.st`](../crates/compiler/src/stdlib.st)) and available in every program.

| Block | Inputs | Outputs |
|---|---|---|
| `TON` on-delay timer | `IN`, `PT` | `Q`, `ET` |
| `TOF` off-delay timer | `IN`, `PT` | `Q`, `ET` |
| `TP` pulse timer | `IN`, `PT` | `Q`, `ET` |
| `CTU` up counter | `CU`, `R`, `PV` | `Q`, `CV` |
| `CTD` down counter | `CD`, `LD`, `PV` | `Q`, `CV` |
| `CTUD` up/down counter | `CU`, `CD`, `R`, `LD`, `PV` | `QU`, `QD`, `CV` |
| `R_TRIG` / `F_TRIG` | `CLK` | `Q`, TRUE for one scan on a rising / falling edge |
| `SR` / `RS` | `S1`, `R` / `S`, `R1` | `Q1` (set / reset dominant) |

Timers use the simulated PLC time, so they are exact and repeatable no matter how fast the host computer is.

## Siemens SCL syntax

| Syntax | Meaning |
|---|---|
| `#Speed` | Local variable (the `#` is optional) |
| `"Motor_Data".Speed` | Quoted names for blocks, global data and instances |
| `REGION Name ... END_REGION` | Foldable region. The name runs to the end of the line. |
| `BEGIN` | Optional, between declarations and code |
| `{ S7_Optimized_Access := 'TRUE' }` | Attributes are ignored |
| `END_FUNCTION_BLOCK;` | Optional `;` after the end keyword |

A Siemens data block can be written as a global structure: `VAR_GLOBAL "Motor_Data" : STRUCT ... END_STRUCT; END_VAR`.

## Type rules

- **Implicit widening only**, following IEC 61131-3: e.g. `SINT → INT → DINT → LINT`, `INT → REAL`, `DINT → LREAL`, `BYTE → WORD → DWORD`. Narrowing needs a conversion function, and the error message tells you which one.
- **Mixed operands** are widened to the smallest common type: `INT + DINT` is a DINT, `UINT + INT` is a DINT.
- **Bit strings and numbers don't mix:** `WORD + 1` is an error; use `WORD_TO_INT`.
- **Conditions** must be BOOL. `IF Count THEN` is an error.
- Keywords and identifiers are **case-insensitive**. A tag keeps the spelling of its declaration.

## Runtime behaviour

| Situation | Result |
|---|---|
| Integer overflow | Wraps around: `32767 + 1 = -32768` for INT |
| Integer division or `MOD` by zero | Result is `0`, the PLC keeps running |
| REAL division by zero | IEEE 754: `inf` or `NaN` |
| REAL → integer conversion | Rounds to the nearest (half to even), saturates at the type limits |
| Narrowing integer conversion | Keeps the lower bits |
| Array index out of bounds | **FAULT** |
| More than 1 000 000 loop iterations in one scan (watchdog) | **FAULT** |
| Call depth above 256 | **FAULT** |
| `MUX` selector out of range | **FAULT** |
| `FOR` with `BY 0` | **FAULT** |

In FAULT the PLC stops scanning and reports the message. Starting it again clears the fault. On every scan the program first reads its tags (so values written from outside are seen), runs once, and writes all variables back.

## Tags

Every elementary variable of the program and every global variable is a tag: `Lamp`, `Buffer[3]`, `Grid[1,2]`, `Motor.Speed`, `T1.ET`. Enumerations appear as DINT. `VAR_TEMP` variables are not tags.

## Direct addresses

A global variable can be located at a direct address of the PLC's memory:

```
VAR_GLOBAL
    Start  AT %IX0.0 : BOOL;
    Lamps  AT %QB0   : BYTE;
    Level  AT %MW10  : INT;
    Speed  AT %VD100 : REAL;
END_VAR
```

`%` + area + size + byte[.bit]. The area is any letters (`I`, `Q`, `M`, `V`, `SM`, `AI`, …); the size is `X` (bit; may be left out: `%I0.0`), `B` (byte), `W` (word) or `D` (double word). The type must fit: BOOL for a bit, BYTE/SINT/USINT for a byte, WORD/INT/UINT for a word, DWORD/DINT/UDINT/REAL for a double word.

Each area is byte memory, big-endian as on S7 CPUs, so variables at overlapping addresses share it: writing `Lamps` changes `%QX0.0` … `%QX0.7`, and `%MW10` is `%MB10` (high byte) and `%MB11` (low byte). Initial values and values written from outside reach the overlapping variables too.

## Not supported yet

| Feature | Notes |
|---|---|
| `VAR_IN_OUT`, `REF_TO`, `POINTER` | Planned |
| Arrays, structures or instances as function parameters | Planned, with `VAR_IN_OUT` |
| `DATE`, `TIME_OF_DAY`, `DATE_AND_TIME`, `LTIME`, `WSTRING`, `CHAR` | Planned |
| More than one `PROGRAM`, tasks with different cycle times | Planned |
| Methods and interfaces (object-oriented extensions) | Later |
