//! Values of the crate as Python objects.

use pyo3::{
    IntoPyObjectExt,
    prelude::*,
    types::{PyDateTime, PyDelta, PyDict, PyList, PyString, PyTzInfo},
};
use siri_transit::{Node, Timestamp};

pub(crate) trait ToPython {
    /// As the value of an attribute.
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>>;
    /// The same without classes of this package: a structure is a `dict`.
    fn plain<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.object(py)
    }
}

macro_rules! numbers {
    ($($t:ty)+) => {$(
        impl ToPython for $t {
            fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
                self.into_bound_py_any(py)
            }
        }
    )+};
}
numbers!(bool u32 u64 i64 f64);

impl ToPython for String {
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(PyString::new(py, self).into_any())
    }
}

/// Types that are a `str` in Python.
macro_rules! strings {
    ($($t:ident)+) => {$(
        impl crate::convert::ToPython for siri_transit::$t {
            fn object<'py>(&self, py: pyo3::Python<'py>) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                Ok(pyo3::types::PyString::new(py, self.as_str()).into_any())
            }
        }
    )+};
}
pub(crate) use strings;
strings!(TimeSource Duration);

/// A `datetime` with the offset that was sent. It has no digits below the microsecond.
impl ToPython for Timestamp {
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let [year, month, day, hour, minute, second] = self.local_parts();
        let zone = if self.offset_minutes() == 0 {
            PyTzInfo::utc(py)?.to_owned()
        } else {
            PyTzInfo::fixed_offset(py, PyDelta::new(py, 0, i32::from(self.offset_minutes()) * 60, 0, true)?)?
        };
        let time = PyDateTime::new(
            py,
            year as i32,
            month as u8,
            day as u8,
            hour as u8,
            minute as u8,
            second as u8,
            self.subsec_nanos() / 1000,
            Some(&zone),
        )?;
        Ok(time.into_any())
    }
}

impl ToPython for Node {
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match self {
            Self::Element(element) => element.object(py),
            Self::Text(text) => text.object(py),
        }
    }
    fn plain<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match self {
            Self::Element(element) => element.plain(py),
            Self::Text(text) => text.object(py),
        }
    }
}

impl<T: ToPython> ToPython for Option<T> {
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.as_ref().map_or_else(|| Ok(py.None().into_bound(py)), |value| value.object(py))
    }
    fn plain<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.as_ref().map_or_else(|| Ok(py.None().into_bound(py)), |value| value.plain(py))
    }
}

fn list<'py, T>(
    py: Python<'py>,
    items: &[T],
    convert: impl Fn(&T) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let items = items.iter().map(convert).collect::<PyResult<Vec<_>>>()?;
    Ok(PyList::new(py, items)?.into_any())
}

impl<T: ToPython> ToPython for Vec<T> {
    fn object<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        list(py, self, |item| item.object(py))
    }
    fn plain<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        list(py, self, |item| item.plain(py))
    }
}

/// `Name(field=value, …)` with the fields that are there, each cut to a readable length.
pub(crate) fn repr(object: &Bound<'_, PyAny>, name: &str, fields: &[&str]) -> PyResult<String> {
    let mut shown = Vec::new();
    for field in fields {
        let value = object.getattr(*field)?;
        // Zero and `False` are values; `None`, `[]` and `""` say nothing.
        if value.is_none() || value.len().is_ok_and(|n| n == 0) {
            continue;
        }
        let text = value.repr()?.to_string();
        let short: String = text.chars().take(60).collect();
        shown.push(if short.len() < text.len() {
            format!("{field}={short}…")
        } else {
            format!("{field}={text}")
        });
    }
    Ok(format!("{name}({})", shown.join(", ")))
}

pub(crate) fn dict<'py>(py: Python<'py>, fields: &[(&str, &dyn ToPython)]) -> PyResult<Bound<'py, PyAny>> {
    let dict = PyDict::new(py);
    for (name, value) in fields {
        dict.set_item(name, value.plain(py)?)?;
    }
    Ok(dict.into_any())
}

/// A frozen class around a type of the crate, with an attribute for each field.
macro_rules! class {
    ($name:ident: $inner:ty { $($field:ident),+ $(,)? }) => {
        #[pyo3::pyclass(frozen, eq, module = "siri_transit")]
        #[derive(PartialEq)]
        pub(crate) struct $name(pub(crate) $inner);

        impl crate::convert::ToPython for $inner {
            fn object<'py>(&self, py: pyo3::Python<'py>) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                Ok(pyo3::Bound::new(py, $name(self.clone()))?.into_any())
            }
            fn plain<'py>(&self, py: pyo3::Python<'py>) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                crate::convert::dict(py, &[$((stringify!($field), &self.$field)),+])
            }
        }

        #[pyo3::pymethods]
        impl $name {
            $(#[getter]
            fn $field<'py>(&self, py: pyo3::Python<'py>) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                crate::convert::ToPython::object(&self.0.$field, py)
            })+
            fn to_dict<'py>(&self, py: pyo3::Python<'py>) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                crate::convert::ToPython::plain(&self.0, py)
            }
            fn __repr__(slf: &pyo3::Bound<'_, Self>) -> pyo3::PyResult<String> {
                crate::convert::repr(slf.as_any(), stringify!($name), &[$(stringify!($field)),+])
            }
        }
    };
}
pub(crate) use class;
