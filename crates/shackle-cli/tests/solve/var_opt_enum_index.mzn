% An access with a var opt enum index: on the MicroZinc target, MiniZinc gave
% infinite bounds for `lb`/`ub` of the erased index (a tuple) in a `let`, and
% failed with "comprehension iterates over an infinite set". 4 solutions: `k`
% absent (and `a` too), or `k` one of `p`, `q`, `r`
enum E = {p, q, r};
enum F = {t, u, v};
array [E] of F: m = array1d(E, [t, u, v]);
var opt E: k;
var opt F: a = m[k];
output ["k = \(k); a = \(a);\n"];
