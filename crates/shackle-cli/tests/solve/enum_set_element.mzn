% A var index into an array of enum sets: on the MicroZinc target, the access
% used to call itself forever, as only `var set of int` had an element overload.
% `i` may be out of range (checked access), `j` may not; 1 solution
enum E = {a, b};
array [1..2] of var set of E: x;
var 0..2: i;
var 1..2: j;
constraint x[1] = {a} /\ x[i] = {b} /\ x[j] = {a};
