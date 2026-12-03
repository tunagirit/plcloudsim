(*
    Tank: fills a simulated tank and controls a pump with hysteresis.
    The pump starts below 20 % and stops above 80 %.

    Run with:  cargo run -p plcloudsim-server -- examples/tank.st
*)
PROGRAM Tank
VAR
    Level     : REAL := 50.0;   (* % *)
    Inflow    : REAL := 0.4;    (* % per scan while the valve is open *)
    Outflow   : REAL := 0.25;   (* % per scan, always *)
    Pump      : BOOL;
    Alarm_Low : BOOL;
    Fill_Count : DINT;
END_VAR
    (* Hysteresis control *)
    IF Level < 20.0 THEN
        IF NOT Pump THEN
            Fill_Count := Fill_Count + 1;
        END_IF;
        Pump := TRUE;
    ELSIF Level > 80.0 THEN
        Pump := FALSE;
    END_IF;

    (* Simple process model *)
    IF Pump THEN
        Level := Level + Inflow;
    END_IF;
    Level := Level - Outflow;

    Alarm_Low := Level < 10.0;
END_PROGRAM
