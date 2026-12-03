(* Traffic light: a state machine with CASE, an enumeration and timers.
   Press Request to let pedestrians cross. *)

TYPE
    Phase : (Green, Yellow, Red, RedYellow);
END_TYPE

PROGRAM TrafficLight
VAR
    Request : BOOL := TRUE;      (* pedestrian button; pressed at start for the demo *)
    State   : Phase := Green;
    Timer   : TON;
    Cycles  : CTU;
    Lamp_Red, Lamp_Yellow, Lamp_Green : BOOL;
    Walk    : BOOL;
END_VAR
VAR CONSTANT
    YellowTime : TIME := T#300ms;
    RedTime    : TIME := T#1s;
END_VAR

    CASE State OF
        Green:
            Timer(IN := Request, PT := T#200ms);
            IF Timer.Q THEN
                State := Yellow;
                Timer(IN := FALSE);
            END_IF;
        Yellow:
            Timer(IN := TRUE, PT := YellowTime);
            IF Timer.Q THEN
                State := Red;
                Timer(IN := FALSE);
            END_IF;
        Red:
            Timer(IN := TRUE, PT := RedTime);
            IF Timer.Q THEN
                State := RedYellow;
                Request := FALSE;
                Timer(IN := FALSE);
            END_IF;
        RedYellow:
            Timer(IN := TRUE, PT := YellowTime);
            IF Timer.Q THEN
                State := Green;
                Timer(IN := FALSE);
            END_IF;
    END_CASE;

    Cycles(CU := State = Red, PV := 100);

    Lamp_Red    := State = Red OR State = RedYellow;
    Lamp_Yellow := State = Yellow OR State = RedYellow;
    Lamp_Green  := State = Green;
    Walk        := State = Red;
END_PROGRAM
