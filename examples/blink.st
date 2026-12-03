(*
    Blink: toggles Lamp every 50 scans.
    With the default 10 ms cycle that is 500 ms on, 500 ms off.

    Run with:  cargo run -p plcloudsim-server -- examples/blink.st
*)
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
END_PROGRAM
