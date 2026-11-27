//! Layer inheritance: a child layer is merged on top of its parent.
//!
//! Rules:
//! - scalar values and lists: the child's value replaces the parent's;
//! - `Option<T>`: `None` in the child keeps the parent's value;
//! - nested structs: merged field by field;
//! - maps: merged key by key.
//!
//! Commands have their own rules (merge by code, parameters by name), see
//! [`crate::model::Command::merge_from`].

use std::collections::BTreeMap;

pub trait Merge {
    /// Applies `child` on top of `self`.
    fn merge_from(&mut self, child: Self);
}

impl<T: Merge> Merge for Option<T> {
    fn merge_from(&mut self, child: Self) {
        match (self.as_mut(), child) {
            (_, None) => {}
            (Some(parent), Some(child)) => parent.merge_from(child),
            (None, Some(child)) => *self = Some(child),
        }
    }
}

impl<T: Merge> Merge for BTreeMap<String, T> {
    fn merge_from(&mut self, child: Self) {
        for (key, value) in child {
            match self.get_mut(&key) {
                Some(parent) => parent.merge_from(value),
                None => {
                    self.insert(key, value);
                }
            }
        }
    }
}

/// Implements [`Merge`] as plain replacement.
#[macro_export]
macro_rules! merge_by_replace {
    ($($ty:ty),* $(,)?) => {
        $(impl $crate::merge::Merge for $ty {
            fn merge_from(&mut self, child: Self) { *self = child; }
        })*
    };
}

/// Implements [`Merge`] for a struct by merging the listed fields.
#[macro_export]
macro_rules! merge_fields {
    ($ty:ty { $($field:ident),* $(,)? }) => {
        impl $crate::merge::Merge for $ty {
            fn merge_from(&mut self, child: Self) {
                $( $crate::merge::Merge::merge_from(&mut self.$field, child.$field); )*
            }
        }
    };
}

merge_by_replace!(bool, u8, u32, u64, i64, f64, String);

impl<T> Merge for Vec<T> {
    fn merge_from(&mut self, child: Self) {
        *self = child;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct Inner {
        a: Option<u32>,
        b: Option<String>,
    }
    merge_fields!(Inner { a, b });

    #[derive(Debug, Default, PartialEq)]
    struct Outer {
        inner: Option<Inner>,
        list: Option<Vec<u32>>,
    }
    merge_fields!(Outer { inner, list });

    #[test]
    fn child_overrides_only_what_it_sets() {
        let mut parent = Outer {
            inner: Some(Inner {
                a: Some(1),
                b: Some("p".into()),
            }),
            list: Some(vec![1, 2]),
        };
        parent.merge_from(Outer {
            inner: Some(Inner {
                a: Some(5),
                b: None,
            }),
            list: None,
        });
        assert_eq!(
            parent,
            Outer {
                inner: Some(Inner {
                    a: Some(5),
                    b: Some("p".into())
                }),
                list: Some(vec![1, 2])
            }
        );
    }

    #[test]
    fn lists_are_replaced_not_appended() {
        let mut parent = Outer {
            inner: None,
            list: Some(vec![1, 2]),
        };
        parent.merge_from(Outer {
            inner: None,
            list: Some(vec![3]),
        });
        assert_eq!(parent.list, Some(vec![3]));
    }
}
