# 📝 Structured Text Support

PLCloudSim compiles IEC 61131-3 **Structured Text** (ST, called SCL by Siemens). The compiler lives in [`crates/compiler`](../crates/compiler) and is shared by the native simulator and the WebAssembly build, so the editor and the simulator always agree on what is valid.

> 🇹🇷 **Türkçe özet:** PLCloudSim, IEC 61131-3 Structured Text (Siemens'te SCL) dilini derler. Şu an desteklenenler: `PROGRAM`, `VAR` / `VAR_INPUT` / `VAR_OUTPUT` blokları, BOOL / INT / DINT / REAL tipleri, atama, `IF / ELSIF / ELSE`, aritmetik, karşılaştırma ve mantık operatörleri, `INT_TO_REAL` gibi tip dönüşüm fonksiyonları. Anahtar kelimeler ve değişken adları büyük/küçük harfe duyarlı değildir. Hatalar satır ve sütun bilgisiyle, hepsi birden raporlanır. Aşağıdaki tabloda nelerin henüz desteklenmediğini görebilirsiniz.

## Example

```iecst
PROGRAM Tank
VAR
    Level : REAL := 50.0;
    Pump  : BOOL;
END_VAR
    IF Level < 20.0 THEN
        Pump := TRUE;
    ELSIF Level > 80.0 THEN
        Pump := FALSE;
    END_IF;
END_PROGRAM
```

More in [`examples/`](../examples).

## What works today

| Feature | Details |
|---|---|
| Program | One `PROGRAM ... END_PROGRAM` per source |
| Variable blocks | `VAR`, `VAR_INPUT`, `VAR_OUTPUT` (all become tags for now) |
| Declarations | `A : INT;`, `A, B : INT;`, initial values `A : INT := 5;` (constants only) |
| Types | `BOOL`, `INT`, `DINT`, `REAL` |
| Statements | `:=` assignment, `IF / ELSIF / ELSE / END_IF` |
| Arithmetic | `+ - * /`, `MOD`, unary `-` |
| Comparison | `= <> < <= > >=` |
| Logic | `AND` (`&`), `OR`, `XOR`, `NOT` |
| Literals | `TRUE`, `FALSE`, `42`, `1_000`, `16#FF`, `2#1010`, `8#17`, `1.5`, `2.0E3` |
| Conversions | `<FROM>_TO_<TO>(x)` for all four types, e.g. `INT_TO_REAL`, `REAL_TO_DINT` |
| Comments | `(* ... *)`, `/* ... */`, `// ...` |

Keywords and identifiers are **case-insensitive**, as the standard requires. A tag keeps the spelling of its declaration.

## Type rules

- **Implicit widening only:** `INT → DINT → REAL`. Narrowing needs a conversion function, and the error message tells you which one.
- **Literals adapt to their context:** in `Speed := Speed + 1` with `Speed : REAL`, the `1` is a REAL.
- **Mixed operands** are widened to the larger type: `INT + DINT` is a DINT.
- **Integer division** truncates: `7 / 2 = 3`. Write `INT_TO_REAL(7) / 2` for `3.5`.
- **Conditions** must be BOOL. `IF Count THEN` is an error.

## Runtime behaviour

| Situation | Result |
|---|---|
| Integer overflow | Wraps around: `32767 + 1 = -32768` for INT |
| Integer division or `MOD` by zero | Result is `0`, the PLC keeps running |
| REAL division by zero | IEEE 754: `inf` or `NaN` |
| `REAL_TO_INT` / `REAL_TO_DINT` | Rounds to the nearest integer, saturates at the type limits |
| `DINT_TO_INT` out of range | Keeps the lower 16 bits |

On every scan, the program first reads its tags (so values written from outside are seen), runs once, and writes all variables back.

## Not supported yet

| Feature | Planned |
|---|---|
| `CASE`, `FOR`, `WHILE`, `REPEAT`, `EXIT`, `RETURN` | Next |
| Timers and counters (`TON`, `TOF`, `TP`, `CTU`, `CTD`), edge detection (`R_TRIG`, `F_TRIG`) | Next |
| `FUNCTION`, `FUNCTION_BLOCK`, instances | Soon |
| More types: `BYTE`, `WORD`, `DWORD`, `LINT`, `LREAL`, `TIME`, `STRING` | Soon |
| Bitwise `AND / OR / XOR / NOT` on integers | With `WORD` types |
| Arrays, structures (`STRUCT`), user-defined types | Later |
| `**` (power), `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL`, `MUX` | Later |
| Typed literals (`INT#5`, `T#5s`) | With `TIME` |
| Siemens SCL extensions (`#local` syntax, `REGION`, `"DB".tag` access) | To be decided |
