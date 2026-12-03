(* Standard function blocks of IEC 61131-3, written in Structured Text.
   They are compiled together with every user program. *)

FUNCTION_BLOCK R_TRIG
VAR_INPUT CLK : BOOL; END_VAR
VAR_OUTPUT Q : BOOL; END_VAR
VAR M : BOOL; END_VAR
    Q := CLK AND NOT M;
    M := CLK;
END_FUNCTION_BLOCK

FUNCTION_BLOCK F_TRIG
VAR_INPUT CLK : BOOL; END_VAR
VAR_OUTPUT Q : BOOL; END_VAR
VAR M : BOOL; END_VAR
    Q := M AND NOT CLK;
    M := CLK;
END_FUNCTION_BLOCK

(* Set-dominant bistable *)
FUNCTION_BLOCK SR
VAR_INPUT S1 : BOOL; R : BOOL; END_VAR
VAR_OUTPUT Q1 : BOOL; END_VAR
    Q1 := S1 OR (NOT R AND Q1);
END_FUNCTION_BLOCK

(* Reset-dominant bistable *)
FUNCTION_BLOCK RS
VAR_INPUT S : BOOL; R1 : BOOL; END_VAR
VAR_OUTPUT Q1 : BOOL; END_VAR
    Q1 := NOT R1 AND (S OR Q1);
END_FUNCTION_BLOCK

(* On-delay timer *)
FUNCTION_BLOCK TON
VAR_INPUT IN : BOOL; PT : TIME; END_VAR
VAR_OUTPUT Q : BOOL; ET : TIME; END_VAR
VAR Running : BOOL; Start : TIME; END_VAR
    IF NOT IN THEN
        Running := FALSE;
        Q := FALSE;
        ET := T#0s;
    ELSE
        IF NOT Running THEN
            Running := TRUE;
            Start := __SYSTEM_TIME();
        END_IF;
        ET := __SYSTEM_TIME() - Start;
        IF ET >= PT THEN
            ET := PT;
            Q := TRUE;
        END_IF;
    END_IF;
END_FUNCTION_BLOCK

(* Off-delay timer *)
FUNCTION_BLOCK TOF
VAR_INPUT IN : BOOL; PT : TIME; END_VAR
VAR_OUTPUT Q : BOOL; ET : TIME; END_VAR
VAR Running : BOOL; Start : TIME; END_VAR
    IF IN THEN
        Running := FALSE;
        Q := TRUE;
        ET := T#0s;
    ELSIF Q THEN
        IF NOT Running THEN
            Running := TRUE;
            Start := __SYSTEM_TIME();
        END_IF;
        ET := __SYSTEM_TIME() - Start;
        IF ET >= PT THEN
            ET := PT;
            Q := FALSE;
            Running := FALSE;
        END_IF;
    END_IF;
END_FUNCTION_BLOCK

(* Pulse timer *)
FUNCTION_BLOCK TP
VAR_INPUT IN : BOOL; PT : TIME; END_VAR
VAR_OUTPUT Q : BOOL; ET : TIME; END_VAR
VAR Last : BOOL; Start : TIME; END_VAR
    IF NOT Q AND IN AND NOT Last THEN
        Q := TRUE;
        Start := __SYSTEM_TIME();
    END_IF;
    IF Q THEN
        ET := __SYSTEM_TIME() - Start;
        IF ET >= PT THEN
            ET := PT;
            Q := FALSE;
        END_IF;
    ELSIF NOT IN THEN
        ET := T#0s;
    END_IF;
    Last := IN;
END_FUNCTION_BLOCK

(* Up counter *)
FUNCTION_BLOCK CTU
VAR_INPUT CU : BOOL; R : BOOL; PV : INT; END_VAR
VAR_OUTPUT Q : BOOL; CV : INT; END_VAR
VAR Edge : R_TRIG; END_VAR
    Edge(CLK := CU);
    IF R THEN
        CV := 0;
    ELSIF Edge.Q AND CV < 32767 THEN
        CV := CV + 1;
    END_IF;
    Q := CV >= PV;
END_FUNCTION_BLOCK

(* Down counter *)
FUNCTION_BLOCK CTD
VAR_INPUT CD : BOOL; LD : BOOL; PV : INT; END_VAR
VAR_OUTPUT Q : BOOL; CV : INT; END_VAR
VAR Edge : R_TRIG; END_VAR
    Edge(CLK := CD);
    IF LD THEN
        CV := PV;
    ELSIF Edge.Q AND CV > -32768 THEN
        CV := CV - 1;
    END_IF;
    Q := CV <= 0;
END_FUNCTION_BLOCK

(* Up/down counter *)
FUNCTION_BLOCK CTUD
VAR_INPUT CU : BOOL; CD : BOOL; R : BOOL; LD : BOOL; PV : INT; END_VAR
VAR_OUTPUT QU : BOOL; QD : BOOL; CV : INT; END_VAR
VAR UpEdge : R_TRIG; DownEdge : R_TRIG; END_VAR
    UpEdge(CLK := CU);
    DownEdge(CLK := CD);
    IF R THEN
        CV := 0;
    ELSIF LD THEN
        CV := PV;
    ELSIF UpEdge.Q AND NOT DownEdge.Q AND CV < 32767 THEN
        CV := CV + 1;
    ELSIF DownEdge.Q AND NOT UpEdge.Q AND CV > -32768 THEN
        CV := CV - 1;
    END_IF;
    QU := CV >= PV;
    QD := CV <= 0;
END_FUNCTION_BLOCK
