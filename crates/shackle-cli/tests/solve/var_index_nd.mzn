% Access to 4-D, 5-D and 6-D arrays with one or two var indices: on the
% MicroZinc target, checking the fixed indices used to reach an unreachable
% internal function. `i` and `k` may be out of range; 1 solution, with
% `(i, j, k, l, m) = (2, 1, 2, 1, 2)`
array [1..2, 1..2, 1..2, 1..2] of var 1..16: x4 =
	array4d(1..2, 1..2, 1..2, 1..2, [v | v in 1..16]);
array [1..2, 1..2, 1..2, 1..2, 1..2] of var 1..32: x5 =
	array5d(1..2, 1..2, 1..2, 1..2, 1..2, [v | v in 1..32]);
array [1..2, 1..2, 1..2, 1..2, 1..2, 1..2] of var 1..64: x6 =
	array6d(1..2, 1..2, 1..2, 1..2, 1..2, 1..2, [v | v in 1..64]);
var 0..2: i;
var 1..2: j;
var 0..2: k;
var 1..2: l;
var 1..2: m;
constraint x4[1, i, 2, j] = 7;
constraint x5[k, 1, 2, 1, 2] = 22;
constraint x6[1, 2, l, 1, 2, m] = 20;
output ["i = \(i); j = \(j); k = \(k); l = \(l); m = \(m);\n"];
