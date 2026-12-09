% Access with var indices to 2-D and 3-D arrays with enum index sets: on the
% MicroZinc target, MiniZinc gave infinite bounds for `lb`/`ub` of the index
% tuple's fields in a `let`, and failed with "comprehension iterates over an
% infinite set". `j` may be out of range; 1 solution, with `(r, j) = (r2, 1)`
% and `(u, v, w) = (r2, 1, s2)`
enum R = {r1, r2};
enum S = {s1, s2};
array [R, 1..2] of var 1..4: x = array2d(R, 1..2, [1, 2, 3, 4]);
array [R, 1..2, S] of var 1..8: y = array3d(R, 1..2, S, [v | v in 1..8]);
var R: r;
var 0..2: j;
var R: u;
var 1..2: v;
var S: w;
constraint x[r, j] = 3;
constraint y[u, v, w] = 6;
output ["r = \(r); j = \(j); u = \(u); v = \(v); w = \(w);\n"];
