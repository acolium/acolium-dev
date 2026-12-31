//! The generated Unicode tables that every build has.
//!
//! They are in a module of their own because rustc lays constants out by their mangled names, and
//! those of nested modules follow the others. Between the small constants, which most scripts use,
//! the large tables would spread those over the program file, and more of it would be in memory.

pub(crate) mod normalization_data;
pub(crate) mod unicode_case_data;
pub(crate) mod unicode_property_data;
pub(crate) mod unicode_sequence_data;
