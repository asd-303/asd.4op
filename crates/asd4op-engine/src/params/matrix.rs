//! The modulation matrix.

use super::{Kind, LAST_TARGET, ParamDef, target};
use crate::{Matrix, MatrixSource, ROUTES, Route};

const FIRST: usize = 200;

/// The id of the parameter that holds the target of a source's route, 0..[`ROUTES`].
pub const fn matrix_target(source: MatrixSource, route: usize) -> usize {
    FIRST + 2 * (ROUTES * source as usize + route)
}

/// The same for how far the source moves that target.
pub const fn matrix_amount(source: MatrixSource, route: usize) -> usize {
    matrix_target(source, route) + 1
}

/// The matrix for a set of parameter values.
pub(super) fn matrix(value: impl Fn(usize) -> f64) -> Matrix {
    Matrix(MatrixSource::ALL.map(|source| {
        std::array::from_fn(|route| Route {
            target: target(value(matrix_target(source, route))),
            amount: value(matrix_amount(source, route)) as f32,
        })
    }))
}

const fn target_row(id: usize, name: &'static str) -> ParamDef {
    ParamDef {
        id,
        name,
        module: "Matrix",
        min: 0.0,
        max: LAST_TARGET,
        default: 0.0,
        kind: Kind::Target,
        shown_as: Kind::Target,
    }
}

const fn amount_row(id: usize, name: &'static str) -> ParamDef {
    ParamDef {
        id,
        name,
        module: "Matrix",
        min: -1.0,
        max: 1.0,
        default: 0.0,
        kind: Kind::SignedPercent,
        shown_as: Kind::SignedPercent,
    }
}

pub(super) const PARAMS: &[ParamDef] = &[
    target_row(200, "Velocity Target 1"),
    amount_row(201, "Velocity Amount 1"),
    target_row(202, "Velocity Target 2"),
    amount_row(203, "Velocity Amount 2"),
    target_row(204, "Key Target 1"),
    amount_row(205, "Key Amount 1"),
    target_row(206, "Key Target 2"),
    amount_row(207, "Key Amount 2"),
    target_row(208, "Aftertouch Target 1"),
    amount_row(209, "Aftertouch Amount 1"),
    target_row(210, "Aftertouch Target 2"),
    amount_row(211, "Aftertouch Amount 2"),
    target_row(212, "Bend Target 1"),
    amount_row(213, "Bend Amount 1"),
    target_row(214, "Bend Target 2"),
    amount_row(215, "Bend Amount 2"),
    target_row(216, "Mod Wheel Target 1"),
    amount_row(217, "Mod Wheel Amount 1"),
    target_row(218, "Mod Wheel Target 2"),
    amount_row(219, "Mod Wheel Amount 2"),
];
