% A 2-D access with var indices that aren't fixed: on the MicroZinc target, the
% checked access used to call itself forever, for every element type. `i` may
% be out of range; 1 solution, with `(i, j) = (2, 1)`
enum E = {a, b};
array [1..2, 1..2] of var 1..2: x;
array [1..2, 1..2] of var E: e;
array [1..2, 1..2] of var set of E: s;
array [1..2, 1..2] of var bool: p;
var 0..2: i;
var 1..2: j;
constraint forall (k, l in 1..2 where not (k = 2 /\ l = 1)) (
	x[k, l] = 1 /\ e[k, l] = a /\ s[k, l] = {} /\ not p[k, l]
);
constraint x[i, j] = 2 /\ e[i, j] = b /\ s[i, j] = {a, b} /\ p[i, j];
