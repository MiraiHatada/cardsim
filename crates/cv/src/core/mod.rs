//! OpenCVの `core` モジュールの関数。

mod arithm;
mod copy;
pub(crate) use copy::reflect101;
pub(crate) mod dxt;
mod mathfuncs;
mod minmax;

pub use arithm::{absdiff, in_range};
pub use copy::{Border, copy_make_border};
pub use mathfuncs::magnitude;
pub use minmax::{MinMaxLoc, min_max_loc, min_max_loc_f32};

#[cfg(feature = "paths")]
pub(crate) use mathfuncs::magnitude_path;
