//! Rewrite var set literals into array2set calls.
//!
//! Needs to be done after enum erasure so that array2set_internal is called with plain integers.

use shackle_hir::{Db, constants::IdentifierRegistry};
use shackle_utils::maybe_grow_stack;

use crate::{
	ArrayLiteral, Expression, ExpressionData, LookupCall, Marker, Model,
	traverse::{Folder, ReplacementMap, fold_expression},
};

struct VarSetLitEraser<'db, Dst: Marker, Src: Marker = ()> {
	model: Model<'db, Dst>,
	replacement_map: ReplacementMap<'db, Dst, Src>,
	ids: &'db IdentifierRegistry<'db>,
}

impl<'db, Dst: Marker, Src: Marker> Folder<'_, 'db, Dst, Src> for VarSetLitEraser<'db, Dst, Src> {
	fn model(&mut self) -> &mut Model<'db, Dst> {
		&mut self.model
	}

	fn replacement_map(&mut self) -> &mut ReplacementMap<'db, Dst, Src> {
		&mut self.replacement_map
	}

	fn fold_expression(
		&mut self,
		db: &'db dyn Db,
		model: &Model<'db, Src>,
		expression: &Expression<'db, Src>,
	) -> Expression<'db, Dst> {
		maybe_grow_stack(|| {
			if let ExpressionData::SetLiteral(sl) = &**expression
				&& expression.ty().is_var_set(db)
			{
				let elements = sl
					.iter()
					.map(|e| self.fold_expression(db, model, e))
					.collect();
				let al =
					Expression::new(db, &self.model, expression.origin(), ArrayLiteral(elements));
				let call = Expression::new(
					db,
					&self.model,
					expression.origin(),
					LookupCall {
						function: self.ids.functions.array2set_internal.into(),
						arguments: vec![al],
					},
				);
				return call;
			}
			fold_expression(self, db, model, expression)
		})
	}
}

/// Desugar var set literals into array2set calls
pub fn desugar_var_set_lit<'db>(
	db: &'db dyn Db,
	model: Model<'db>,
) -> shackle_diagnostics::Result<Model<'db>> {
	log::info!("Desugaring var set literals");
	let ids = IdentifierRegistry::lookup(db);
	let mut eraser = VarSetLitEraser {
		model: Model::default(),
		replacement_map: ReplacementMap::default(),
		ids,
	};
	eraser.add_model(db, &model);
	Ok(eraser.model)
}

#[cfg(test)]
mod tests {
	use expect_test::expect;

	use crate::transform::{Transform, tests::check_no_stdlib};

	#[test]
	fn test_erase_var_set_lit() {
		check_no_stdlib(
			Transform::DesugarVarSetLit,
			r#"
                function var set of int: array2set_internal(array [int] of var int: x);
                any: not_erased = {1, 2, 3};
                var int: v;
                any: erased = {1, v};
            "#,
			expect!([r#"
    function var set of int: array2set_internal(array [int] of var int: x);
    set of int: not_erased = {1, 2, 3};
    var int: v;
    var set of int: erased = array2set_internal([1, v]);
    solve satisfy;
"#]),
		);
	}
}
