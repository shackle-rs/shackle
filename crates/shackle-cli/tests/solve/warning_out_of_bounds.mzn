% A par array access out of bounds is undefined, and reported as a warning
array [1..3] of int: a = [1, 2, 3];
int: i = 4;
var 1..3: x;
constraint x = 1 \/ x = a[i];
