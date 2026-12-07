% A superclass without attributes, whose data is the empty tuple `()`: an
% object of a subclass with data converts to it, and has the same identity.
class A ();
class B extends A ( 1..2: k );
new B: b = (k: 2);
A: a = b;
set of new A: as = [(), ()];
output ["\(card(A)) \(b.k) \(a == b)\n"];
