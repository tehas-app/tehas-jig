//! The laws every `Harness` keeps, one function each. A law
//! takes the implementation under test and answers `Ok` or what it found
//! broken; `run_laws` runs them all.

#[allow(unused_imports)]
use super::run_laws::{Law, broken, hold};
#[allow(unused_imports)]
use super::*;

/// Every start names the image it runs.
pub fn a_start_names_an_image(h: &mut dyn Harness) -> Law {
    const LAW: &str = "laws::a_start_names_an_image";
    match h.start(&Attempt { issue: 1 }, Limits { minutes: 5 }) {
        Ok(s) => hold(!s.image.is_empty(), LAW, || "an empty image".into()),
        Err(e) => broken(LAW, format!("{e:?}")),
    }
}

/// Two asks answer the same features.
pub fn features_are_stable(h: &mut dyn Harness) -> Law {
    const LAW: &str = "laws::features_are_stable";
    let a = h.features();
    let b = h.features();
    hold(a == b, LAW, || format!("{a:?} then {b:?}"))
}
