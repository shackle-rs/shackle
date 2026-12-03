//! Erase option types
//! - Replace a non optional literal `x` with `(true, x)` if needed to coerce to optional
//! - Replace `<>` with `(false, ⊥)`
//! - Replace `opt T` with `tuple(bool, T)`
//! - Make `occurs(x)` return `x.1` and `deopt(x)` return `x.2`
//! - Fix the value of an absent variable (`mzn_opt_channel`), so that it has one
//!   representation, the one `<>` erases to
//!
//! Does not handle records, so records must be erased into tuples first

use shackle_diagnostics::Result;
use shackle_hir::{
	BooleanLiteral, IntegerLiteral, OptType, VarType, constants::IdentifierRegistry,
};
use shackle_ty::{Ty, TyData, registry::TypeRegistry};
use shackle_utils::maybe_grow_stack;

use crate::{
	Constraint, Db, Declaration, DeclarationId, Domain, DomainData, DummyValue, Expression,
	ExpressionData, FunctionId, Item, Let, LetItem, LookupCall, Marker, Model, TupleAccess,
	TupleLiteral,
	source::Origin,
	traverse::{
		Folder, ReplacementMap, add_function, fold_domain, fold_expression, fold_function_body,
	},
};

struct OptEraser<'db, Dst: Marker, Src: Marker = ()> {
	model: Model<'db, Dst>,
	replacement_map: ReplacementMap<'db, Dst, Src>,
	ids: &'db IdentifierRegistry<'db>,
	tys: &'db TypeRegistry<'db>,
	/// Whether the declaration being folded is a variable (top-level or in a
	/// `let`), rather than a parameter or a generator's
	folding_variable: bool,
}

impl<'db, Dst: Marker, Src: Marker> Folder<'_, 'db, Dst, Src> for OptEraser<'db, Dst, Src> {
	fn model(&mut self) -> &mut Model<'db, Dst> {
		&mut self.model
	}

	fn replacement_map(&mut self) -> &mut ReplacementMap<'db, Dst, Src> {
		&mut self.replacement_map
	}

	fn add_function(&mut self, db: &'db dyn Db, model: &Model<'db, Src>, f: FunctionId<'db, Src>) {
		if model[f].name() == self.ids.functions.mzn_construct_opt
			|| model[f].name() == self.ids.functions.mzn_destruct_opt
			|| model[f].name() == self.ids.functions.val2opt
		{
			// Remove mzn_construct_opt/mzn_destruct_opt/val2opt
			return;
		}
		let _ = add_function(self, db, model, f);
	}

	fn fold_function_body(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		f: FunctionId<'db, Src>,
	) {
		if model[f].name() == self.ids.functions.mzn_construct_opt
			|| model[f].name() == self.ids.functions.mzn_destruct_opt
			|| model[f].name() == self.ids.functions.val2opt
		{
			// Remove mzn_construct_opt/mzn_destruct_opt/val2opt
			return;
		}
		fold_function_body(self, db, model, f)
	}

	fn add_variable_declaration(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		d: DeclarationId<'db, Src>,
	) {
		self.folding_variable = true;
		self.add_declaration(db, model, d);
		self.folding_variable = false;
	}

	fn fold_declaration(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		d: &Declaration<'db, Src>,
	) -> Declaration<'db, Dst> {
		let variable = std::mem::take(&mut self.folding_variable);
		let mut declaration =
			Declaration::new(d.top_level(), self.fold_domain(db, model, d.domain()));
		if let Some(name) = d.name() {
			declaration.set_name(name);
		}
		declaration.annotations_mut().extend(
			d.annotations()
				.iter()
				.map(|ann| self.fold_expression(db, model, ann)),
		);
		if let Some(def) = d.definition() {
			if matches!(&**def, ExpressionData::Absent) {
				// Transform `<>` into `(false, ...)`
				let origin = def.origin();
				let bool_false = Expression::new(db, &self.model, origin, BooleanLiteral(false));
				let bottom = DummyValue(declaration.ty().fields(db).unwrap()[1]).build_no_bottom(
					db,
					&mut self.model,
					origin,
				);
				declaration.set_definition(Expression::new(
					db,
					&self.model,
					origin,
					TupleLiteral(vec![bool_false, bottom]),
				));
			} else {
				declaration.set_definition(self.fold_expression(db, model, def));
			}
			declaration.validate(db);
		} else if let DomainData::Bounded(e) = &**d.domain()
			&& d.ty().inst(db) == Some(VarType::Var)
			&& d.ty().opt(db) == Some(OptType::Opt)
		{
			// Cannot leave domain in tuple type-inst
			let origin = e.origin();
			let dom = self.fold_expression(db, model, e);
			let dom_decl = Declaration::from_expression(db, false, dom);
			let dom_idx = self.model.add_declaration(Item::new(dom_decl, origin));
			let dom = Expression::new(db, &self.model, origin, dom_idx);
			// The value of an absent variable is in its domain too
			let deopt = Domain::bounded(
				db,
				origin,
				VarType::Var,
				OptType::NonOpt,
				Expression::new(
					db,
					&self.model,
					origin,
					LookupCall {
						function: self.ids.functions.mzn_opt_domain.into(),
						arguments: vec![dom.clone()],
					},
				),
			);
			let opt_var = self.create_opt_var(db, origin, deopt, Some(dom));
			declaration.set_definition(Expression::new(
				db,
				&self.model,
				e.origin(),
				Let {
					items: vec![LetItem::Declaration(dom_idx)],
					in_expression: Box::new(opt_var),
				},
			));
		} else if variable
			&& d.ty().inst(db) == Some(VarType::Var)
			&& d.ty().opt(db) == Some(OptType::Opt)
			&& let DomainData::Set(element, _) = &**d.domain()
		{
			// A set variable keeps its element domain, which the value of an
			// absent set, `{}`, is in (the cardinality is a constraint by now)
			let origin = d.domain().origin();
			let element = self.fold_domain(db, model, element);
			let deopt = Domain::set(db, origin, VarType::Var, OptType::NonOpt, element);
			let opt_var = self.create_opt_var(db, origin, deopt, None);
			declaration.set_definition(opt_var);
		} else if variable
			&& d.ty().inst(db) == Some(VarType::Var)
			&& d.ty().opt(db) == Some(OptType::Opt)
			&& matches!(
				d.ty().lookup(db),
				TyData::Boolean(..) | TyData::Integer(..) | TyData::Float(..)
			) {
			// A variable without a domain: its value when absent is still fixed
			let origin = d.domain().origin();
			let deopt = Domain::unbounded(
				db,
				origin,
				declaration
					.ty()
					.fields(db)
					.expect("an erased optional value is a tuple")[1],
			);
			let opt_var = self.create_opt_var(db, origin, deopt, None);
			declaration.set_definition(opt_var);
		}
		declaration
	}

	fn fold_domain(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		domain: &Domain<'db, Src>,
	) -> Domain<'db, Dst> {
		maybe_grow_stack(|| {
			let origin = domain.origin();
			if let Some(OptType::Opt) = domain.ty().opt(db) {
				// Convert into tuple of occurs boolean and non-optional value
				let occurs = if let Some(VarType::Var) = domain.ty().inst(db) {
					self.tys.var_bool
				} else {
					self.tys.par_bool
				};
				// The value of an opt tuple keeps its fields' domains, whose own
				// opt types are erased too
				let deopt = match &**domain {
					DomainData::Tuple(ds) => self.fold_domain(
						db,
						model,
						&Domain::tuple(db, origin, OptType::NonOpt, ds.iter().cloned()),
					),
					_ => Domain::unbounded(db, origin, domain.ty().make_occurs(db)),
				};
				return Domain::tuple(
					db,
					origin,
					OptType::NonOpt,
					[Domain::unbounded(db, origin, occurs), deopt],
				);
			}
			fold_domain(self, db, model, domain)
		})
	}

	fn fold_expression(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		expression: &Expression<'db, Src>,
	) -> Expression<'db, Dst> {
		let origin = expression.origin();
		let mut folded = maybe_grow_stack(|| {
			match &**expression {
				ExpressionData::Absent => {
					unreachable!("<> should have been replaced in a let declaration coercion")
				}
				ExpressionData::Call(c) if c.matches_builtin(model, self.ids.functions.val2opt) => {
					// Known to occur, transform `x` into `(true, x)`
					log::debug!("Erasing val2opt at {}", origin.pretty_print(db));
					assert_eq!(c.arguments.len(), 1, "val2opt should have one argument");
					let bool_true = Expression::new(db, &self.model, origin, BooleanLiteral(true));
					let value = self.fold_expression(db, model, &c.arguments[0]);
					Expression::new(
						db,
						&self.model,
						origin,
						TupleLiteral(vec![bool_true, value]),
					)
				}
				ExpressionData::Call(c)
					if c.matches_builtin(model, self.ids.functions.mzn_construct_opt)
						|| c.matches_builtin(model, self.ids.functions.mzn_destruct_opt) =>
				{
					// Remove calls to mzn_construct_opt/mzn_destruct_opt
					self.fold_expression(db, model, &c.arguments[0])
				}
				ExpressionData::TupleAccess(ta) if ta.tuple.ty().opt(db) == Some(OptType::Opt) => {
					// A field of an opt tuple occurs when the tuple does: `(t.1,
					// t.2.k)`, or `(t.1 /\ t.2.k.1, t.2.k.2)` for an opt field
					let field_is_opt = ta.tuple.ty().fields(db).unwrap()[(ta.field.0 - 1) as usize]
						.opt(db)
						== Some(OptType::Opt);
					let tuple = self.fold_expression(db, model, &ta.tuple);
					let decl = Declaration::from_expression(db, false, tuple);
					let idx = self.model.add_declaration(Item::new(decl, origin));
					let ident = Expression::new(db, &self.model, origin, idx);
					let occurs = Expression::new(
						db,
						&self.model,
						origin,
						TupleAccess {
							tuple: Box::new(ident.clone()),
							field: IntegerLiteral(1),
						},
					);
					let value = Expression::new(
						db,
						&self.model,
						origin,
						TupleAccess {
							tuple: Box::new(ident),
							field: IntegerLiteral(2),
						},
					);
					let field = Expression::new(
						db,
						&self.model,
						origin,
						TupleAccess {
							tuple: Box::new(value),
							field: ta.field,
						},
					);
					let (occurs, field) = if field_is_opt {
						let field_occurs = Expression::new(
							db,
							&self.model,
							origin,
							TupleAccess {
								tuple: Box::new(field.clone()),
								field: IntegerLiteral(1),
							},
						);
						let field_value = Expression::new(
							db,
							&self.model,
							origin,
							TupleAccess {
								tuple: Box::new(field),
								field: IntegerLiteral(2),
							},
						);
						let both = Expression::new(
							db,
							&self.model,
							origin,
							LookupCall {
								function: self.ids.functions.and.into(),
								arguments: vec![occurs, field_occurs],
							},
						);
						(both, field_value)
					} else {
						(occurs, field)
					};
					Expression::new(
						db,
						&self.model,
						origin,
						Let {
							items: vec![LetItem::Declaration(idx)],
							in_expression: Box::new(Expression::new(
								db,
								&self.model,
								origin,
								TupleLiteral(vec![occurs, field]),
							)),
						},
					)
				}
				_ => fold_expression(self, db, model, expression),
			}
		});
		if expression.ty() == self.tys.par_opt_bool || expression.ty() == self.tys.var_opt_bool {
			folded = Expression::new(
				db,
				&self.model,
				origin,
				LookupCall {
					function: self.ids.functions.mzn_default_partial.into(),
					arguments: vec![
						folded,
						Expression::new(
							db,
							&self.model,
							origin,
							TupleLiteral(vec![
								Expression::new(db, &self.model, origin, BooleanLiteral(true)),
								Expression::new(db, &self.model, origin, BooleanLiteral(false)),
							]),
						),
					],
				},
			);
		}
		assert!(
			folded.ty().opt(db) != Some(OptType::Opt),
			"Did not erase opt for {:?} got {:?}) at {}",
			expression,
			folded,
			expression.origin().pretty_print(db)
		);
		folded
	}
}

impl<'db, Src: Marker, Dst: Marker> OptEraser<'db, Dst, Src> {
	/// The erased form `(occurs, value)` of an optional variable, where `value`
	/// has the domain `deopt`. `mzn_opt_channel` fixes `value` when the variable
	/// is absent (and, with the variable's domain `domain` if that lacks this
	/// value, makes `value` decide whether it occurs).
	fn create_opt_var(
		&mut self,
		db: &'db dyn Db,
		origin: Origin<'db>,
		deopt: Domain<'db, Dst>,
		domain: Option<Expression<'db, Dst>>,
	) -> Expression<'db, Dst> {
		let occurs_decl = Declaration::new(false, Domain::unbounded(db, origin, self.tys.var_bool));
		let deopt_decl = Declaration::new(false, deopt);
		let tuple_ty = Ty::tuple(db, [occurs_decl.ty(), deopt_decl.ty()]);
		let occurs = self.model.add_declaration(Item::new(occurs_decl, origin));
		let deopt = self.model.add_declaration(Item::new(deopt_decl, origin));

		let mut tuple_decl = Declaration::new(false, Domain::unbounded(db, origin, tuple_ty));
		tuple_decl.set_definition(Expression::new(
			db,
			&self.model,
			origin,
			TupleLiteral(vec![
				Expression::new(db, &self.model, origin, occurs),
				Expression::new(db, &self.model, origin, deopt),
			]),
		));
		let tuple = self.model.add_declaration(Item::new(tuple_decl, origin));

		let channel = Constraint::new(
			false,
			Expression::new(
				db,
				&self.model,
				origin,
				LookupCall {
					function: self.ids.functions.mzn_opt_channel.into(),
					arguments: [Expression::new(db, &self.model, origin, tuple)]
						.into_iter()
						.chain(domain)
						.collect(),
				},
			),
		);

		let constraint = self.model.add_constraint(Item::new(channel, origin));
		Expression::new(
			db,
			&self.model,
			origin,
			Let {
				items: vec![
					LetItem::Declaration(occurs),
					LetItem::Declaration(deopt),
					LetItem::Declaration(tuple),
					LetItem::Constraint(constraint),
				],
				in_expression: Box::new(Expression::new(db, &self.model, origin, tuple)),
			},
		)
	}
}

/// Erase types which are not present in MicroZinc
pub fn erase_opt<'db>(db: &'db dyn Db, model: Model<'db>) -> Result<Model<'db>> {
	log::info!("Erasing option types");
	let mut c = OptEraser {
		model: Model::with_capacities(&model.item_counts()),
		replacement_map: ReplacementMap::default(),
		ids: IdentifierRegistry::lookup(db),
		tys: TypeRegistry::lookup(db),
		folding_variable: false,
	};
	c.add_model(db, &model);
	Ok(c.model)
}

#[cfg(test)]
mod tests {
	use expect_test::expect;

	use crate::transform::{Transform, tests::check_no_stdlib};

	#[test]
	fn test_option_type_erasure() {
		check_no_stdlib(
			vec![Transform::TopDownType, Transform::EraseOpt],
			r#"
				function any $T: mzn_default_partial(any $T: x, any $T: y);
				function var opt $T: val2opt(var $T: x);
				function opt $T: val2opt($T: x);
				function set of int: mzn_opt_domain(set of int: x);
				predicate mzn_opt_channel(var opt int: x, set of int: s);
                opt int: x = 2;
				opt bool: y = <>;
				var opt {1, 2, 3}: a;
				opt int: b = if true then 1 else <> endif;
				array [int] of opt int: c = [1, <>];
				tuple(int, opt int): d;
				tuple(opt int, opt int): e = d;
				function opt int: foo(opt int: x) = 1;
				any: f = foo(1);
            "#,
			expect!([r#"
    function any $T: mzn_default_partial(any $T: x, any $T: y);
    function set of int: mzn_opt_domain(set of int: x);
    predicate mzn_opt_channel(tuple(var bool, var int): x, set of int: s);
    tuple(bool, int): x = (true, 2);
    tuple(bool, bool): y = mzn_default_partial(let {
      tuple(bool, bool): _DECL_7 = (false, false);
    } in mzn_default_partial(_DECL_7, (true, false)), (true, false));
    tuple(var bool, var int): a = let {
      set of int: _DECL_9 = {1, 2, 3};
    } in let {
      var bool: _DECL_10;
      var mzn_opt_domain(_DECL_9): _DECL_11;
      tuple(var bool, var int): _DECL_12 = (_DECL_10, _DECL_11);
      constraint mzn_opt_channel(_DECL_12, _DECL_9);
    } in _DECL_12;
    tuple(bool, int): b = if true then (true, 1) else let {
      tuple(bool, int): _DECL_14 = (false, 0);
    } in _DECL_14 endif;
    array [int] of tuple(bool, int): c = [(true, 1), let {
      tuple(bool, int): _DECL_16 = (false, 0);
    } in _DECL_16];
    tuple(int, tuple(bool, int)): d;
    tuple(tuple(bool, int), tuple(bool, int)): e = let {
      tuple(int, tuple(bool, int)): _DECL_19 = d;
    } in ((true, (_DECL_19).1), (_DECL_19).2);
    function tuple(bool, int): foo(tuple(bool, int): x) = (true, 1);
    tuple(bool, int): f = foo((true, 1));
    solve satisfy;
"#]),
		);
	}

	#[test]
	fn test_opt_tuple_erasure() {
		// An opt tuple is `(occurs, value)` with its fields' own opt erased
		// too, and a field of it occurs when the tuple (and the field) does
		check_no_stdlib(
			vec![
				Transform::TopDownType,
				Transform::EraseRecord,
				Transform::EraseOpt,
			],
			r#"
				function any $T: mzn_default_partial(any $T: x, any $T: y);
				function var opt $T: val2opt(var $T: x);
				function opt $T: val2opt($T: x);
				test '/\'(bool: x, bool: y);
				opt tuple(int, opt int): t = (1, <>);
				opt tuple(int, opt int): u = <>;
				opt record({1, 2, 3}: v): r = (v: 2);
				opt int: a = t.1;
				opt int: b = t.2;
				opt int: c = r.v;
			"#,
			expect!([r#"
    function any $T: mzn_default_partial(any $T: x, any $T: y);
    function bool: '/\'(bool: x, bool: y);
    tuple(bool, tuple(int, tuple(bool, int))): t = (true, (1, let {
      tuple(bool, int): _DECL_5 = (false, 0);
    } in _DECL_5));
    tuple(bool, tuple(int, tuple(bool, int))): u = let {
      tuple(bool, tuple(int, tuple(bool, int))): _DECL_7 = (false, (0, (false, 0)));
    } in _DECL_7;
    tuple(bool, tuple({1, 2, 3})): r = (true, (2,));
    tuple(bool, int): a = let {
      tuple(bool, tuple(int, tuple(bool, int))): _DECL_10 = t;
    } in ((_DECL_10).1, ((_DECL_10).2).1);
    tuple(bool, int): b = let {
      tuple(bool, tuple(int, tuple(bool, int))): _DECL_12 = t;
    } in ('/\'((_DECL_12).1, (((_DECL_12).2).2).1), (((_DECL_12).2).2).2);
    tuple(bool, int): c = let {
      tuple(bool, tuple(int)): _DECL_14 = r;
    } in ((_DECL_14).1, ((_DECL_14).2).1);
    solve satisfy;
"#]),
		);
	}

	/// A variable without a domain still has its value fixed when absent; a
	/// parameter is not a variable
	#[test]
	fn test_option_type_erasure_unbounded_variable() {
		check_no_stdlib(
			vec![Transform::TopDownType, Transform::EraseOpt],
			r#"
				function any $T: mzn_default_partial(any $T: x, any $T: y);
				predicate mzn_opt_channel(var opt bool: x);
				predicate mzn_opt_channel(var opt int: x);
				function var bool: occurs(var opt bool: x);
				var opt bool: p;
				var opt int: q;
				var bool: r = let { var opt bool: z } in occurs(z);
				function var bool: g(var opt bool: w) = occurs(w);
            "#,
			expect![[r#"
    function any $T: mzn_default_partial(any $T: x, any $T: y);
    predicate mzn_opt_channel(tuple(var bool, var bool): x);
    predicate mzn_opt_channel(tuple(var bool, var int): x);
    predicate occurs(tuple(var bool, var bool): x);
    tuple(var bool, var bool): p = let {
      var bool: _DECL_6;
      var bool: _DECL_7;
      tuple(var bool, var bool): _DECL_8 = (_DECL_6, _DECL_7);
      constraint mzn_opt_channel(_DECL_8);
    } in _DECL_8;
    tuple(var bool, var int): q = let {
      var bool: _DECL_10;
      var int: _DECL_11;
      tuple(var bool, var int): _DECL_12 = (_DECL_10, _DECL_11);
      constraint mzn_opt_channel(_DECL_12);
    } in _DECL_12;
    var bool: r = let {
      tuple(var bool, var bool): z = let {
      var bool: _DECL_14;
      var bool: _DECL_15;
      tuple(var bool, var bool): _DECL_16 = (_DECL_14, _DECL_15);
      constraint mzn_opt_channel(_DECL_16);
    } in _DECL_16;
    } in occurs(mzn_default_partial(z, (true, false)));
    function var bool: g(tuple(var bool, var bool): w) = occurs(mzn_default_partial(w, (true, false)));
    solve satisfy;
"#]],
		);
	}

	/// A set variable keeps its element domain, which the value of an absent
	/// set, `{}`, is in
	#[test]
	fn test_option_type_erasure_set_variable() {
		check_no_stdlib(
			vec![Transform::TopDownType, Transform::EraseOpt],
			r#"
				function any $T: mzn_default_partial(any $T: x, any $T: y);
				predicate mzn_opt_channel(var opt set of int: x);
				var opt set of {1, 2, 3}: s;
            "#,
			expect![[r#"
    function any $T: mzn_default_partial(any $T: x, any $T: y);
    predicate mzn_opt_channel(tuple(var bool, var set of int): x);
    tuple(var bool, var set of int): s = let {
      var bool: _DECL_4;
      var set of {1, 2, 3}: _DECL_5;
      tuple(var bool, var set of int): _DECL_6 = (_DECL_4, _DECL_5);
      constraint mzn_opt_channel(_DECL_6);
    } in _DECL_6;
    solve satisfy;
"#]],
		);
	}

	#[test]
	fn test_option_type_erasure_2() {
		check_no_stdlib(
			vec![Transform::TopDownType, Transform::EraseOpt],
			r#"
			function var opt $T: val2opt(var $T: x);
			function opt $T: val2opt($T: x);
			function array [int] of var opt int: arrayXd(array [int] of var int, array [int] of var opt int);
			function int: foo(array [int] of var opt int: x);
			function set of int: bar(int: a, int: b);
			function var int: qux(array [int] of var int: x) = let {
				var bar(foo(x), foo(x)): r;
			} in r;
			"#,
			expect!([r#"
    function array [int] of tuple(var bool, var int): arrayXd(array [int] of var int: _DECL_1, array [int] of tuple(var bool, var int): _DECL_2);
    function int: foo(array [int] of tuple(var bool, var int): x);
    function set of int: bar(int: a, int: b);
    function var int: qux(array [int] of var int: x) = let {
      var bar(foo(let {
      array [int] of var int: _DECL_7 = x;
    } in arrayXd(_DECL_7, [(true, _DECL_8) | _DECL_8 in _DECL_7])), foo(let {
      array [int] of var int: _DECL_9 = x;
    } in arrayXd(_DECL_9, [(true, _DECL_10) | _DECL_10 in _DECL_9]))): r;
    } in r;
    solve satisfy;
"#]),
		);
	}

	#[test]
	fn test_opt_bool_erase() {
		check_no_stdlib(
			vec![Transform::TopDownType, Transform::EraseOpt],
			r#"
    		function any $T: mzn_default_partial(any $T: x, any $T: y);
			opt bool: b = let {
				constraint false;
			} in <>;
			"#,
			expect!([r#"
    function any $T: mzn_default_partial(any $T: x, any $T: y);
    tuple(bool, bool): b = mzn_default_partial(let {
      constraint false;
    } in mzn_default_partial(let {
      tuple(bool, bool): _DECL_3 = (false, false);
    } in mzn_default_partial(_DECL_3, (true, false)), (true, false)), (true, false));
    solve satisfy;
"#]),
		);
	}
}
