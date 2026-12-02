% Var roots of classes without free attributes: `Tag` has none, and `Unit`
% only a computed one, so all that's left to decide is which objects exist.
class Tag ();
class Unit ( int: size = 3 );
var new Tag: t;
var opt new Tag: o;
var set(1..2) of new Unit: us;
output ["\(occurs(o)) \(card(Tag)) \(card(us)) \([u.size | u in us])\n"];
