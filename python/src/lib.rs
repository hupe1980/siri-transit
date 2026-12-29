//! The native module `siri_transit._native`; `python/siri_transit` wraps it.
//!
//! Each type of the crate has a class around it. A field becomes a Python object when it is asked for.

use std::{
    collections::BTreeMap,
    io::{self, BufReader, Read},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBytes, PyDateTime, PyTzInfo},
};
use siri_transit::{Error, Feed, Finding, Findings, Level, Limits, Record, Timestamp};

mod convert;
/// Generated from the model of the crate.
mod records;

use convert::{class, repr};
use records::{Call, Delivery, Frame, Journey, Situation, Vehicle};

pyo3::create_exception!(siri_transit, SiriError, PyValueError, "The document cannot be read.");

class!(Header: siri_transit::Header {
    version, message, response_timestamp, producer_ref, status, more_data, attributes, extra
});
class!(CallTime: siri_transit::CallTime { time, source, delay_seconds });
class!(Attribute: siri_transit::Attribute { name, namespace, value });
class!(Text: siri_transit::Text { value, lang, overridden });
class!(Element: siri_transit::Element { name, namespace, attributes, children });
class!(Extra: siri_transit::Extra { elements, attributes });

#[pymethods]
impl Text {
    fn __str__(&self) -> &str {
        &self.0.value
    }
}

#[pymethods]
impl Element {
    fn get(&self, name: &str) -> Option<Self> {
        self.0.get(name).cloned().map(Self)
    }
    #[getter]
    fn text(&self) -> String {
        self.0.text()
    }
}

#[pymethods]
impl Extra {
    fn get(&self, name: &str) -> Option<Element> {
        self.0.get(name).cloned().map(Element)
    }
    fn __len__(&self) -> usize {
        self.0.elements.len() + self.0.attributes.len()
    }
}

#[pymethods]
impl Journey {
    fn calls(&self) -> Vec<Call> {
        self.0.calls().cloned().map(Call).collect()
    }
    #[getter]
    fn id(&self) -> Option<&str> {
        self.0.id()
    }
    #[getter]
    fn day(&self) -> Option<&str> {
        self.0.day()
    }
    #[getter]
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

#[pymethods]
impl Call {
    #[getter]
    fn arrival(&self) -> Option<CallTime> {
        self.0.arrival().map(CallTime)
    }
    #[getter]
    fn departure(&self) -> Option<CallTime> {
        self.0.departure().map(CallTime)
    }
    #[getter]
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

#[pymethods]
impl Situation {
    #[getter]
    fn reason(&self) -> Option<&str> {
        self.0.reason()
    }
    fn is_valid_at(&self, time: &Bound<'_, PyDateTime>) -> PyResult<bool> {
        if time.getattr("tzinfo")?.is_none() {
            return Err(PyValueError::new_err("the time needs a zone, such as datetime.now(timezone.utc)"));
        }
        let utc = time.call_method1("astimezone", (PyTzInfo::utc(time.py())?,))?;
        let text: String = utc.call_method0("isoformat")?.extract()?;
        let time: Timestamp =
            text.parse().map_err(|_| PyValueError::new_err("not a time of the calendar"))?;
        Ok(self.0.is_valid_at(time))
    }
}

/// An element without a type, and where it stood.
#[pyclass(frozen, get_all, module = "siri_transit")]
struct Other {
    level: &'static str,
    element: Py<Element>,
}

#[pymethods]
impl Other {
    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf.as_any(), "Other", &["level", "element"])
    }
}

#[pyclass(name = "Finding", frozen, get_all, module = "siri_transit")]
#[derive(Clone)]
struct PyFinding {
    kind: &'static str,
    record: String,
    path: String,
    expected: &'static str,
    text: String,
    position: u64,
    line: String,
}

impl From<&Finding> for PyFinding {
    fn from(f: &Finding) -> Self {
        Self {
            kind: f.kind.as_str(),
            record: f.record.clone(),
            path: f.path.clone(),
            expected: f.expected,
            text: f.text.clone(),
            position: f.position,
            line: f.to_string(),
        }
    }
}

#[pymethods]
impl PyFinding {
    fn __str__(&self) -> &str {
        &self.line
    }
    fn __repr__(&self) -> String {
        format!("<Finding {}>", self.line)
    }
}

/// The findings kept in full as a sequence, and the number of all by kind.
#[pyclass(name = "Findings", frozen, get_all, module = "siri_transit")]
#[derive(Clone)]
struct PyFindings {
    total: u64,
    counts: BTreeMap<&'static str, u64>,
    kept: Vec<PyFinding>,
}

impl From<&Findings> for PyFindings {
    fn from(f: &Findings) -> Self {
        Self {
            total: f.total(),
            counts: f.counts().map(|(kind, n)| (kind.as_str(), n)).collect(),
            kept: f.iter().map(Into::into).collect(),
        }
    }
}

#[pymethods]
impl PyFindings {
    fn __iter__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.getattr("kept")?.call_method0("__iter__")
    }
    fn __getitem__<'py>(slf: &Bound<'py, Self>, index: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        slf.getattr("kept")?.get_item(index)
    }
    /// Number of those kept; `total` counts all.
    fn __len__(&self) -> usize {
        self.kept.len()
    }
    fn __bool__(&self) -> bool {
        self.total > 0
    }
    fn __repr__(&self) -> String {
        let counts: Vec<_> = self.counts.iter().map(|(kind, n)| format!("{n} x {kind}")).collect();
        format!("Findings({})", counts.join(", "))
    }
}

/// Reads from an object with `read(n)`, and keeps the exception it raises.
struct Source {
    object: Py<PyAny>,
    raised: Arc<Mutex<Option<PyErr>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Python::attach(|py| {
            let mut read = || -> PyResult<usize> {
                let data = self.object.bind(py).call_method1("read", (buf.len(),))?;
                let data = data.cast::<PyBytes>()?.as_bytes();
                if data.len() > buf.len() {
                    return Err(PyValueError::new_err("read(n) returned more than n bytes"));
                }
                buf[..data.len()].copy_from_slice(data);
                Ok(data.len())
            };
            read().map_err(|e| {
                *lock(&self.raised) = Some(e);
                io::Error::other("the Python object raised")
            })
        })
    }
}

type Inner = Feed<BufReader<Source>>;

#[pyclass(name = "Feed", frozen, module = "siri_transit")]
struct PyFeed {
    feed: Mutex<Inner>,
    raised: Arc<Mutex<Option<PyErr>>>,
}

fn error(raised: &Mutex<Option<PyErr>>, error: &Error) -> PyErr {
    lock(raised).take().unwrap_or_else(|| SiriError::new_err(error.to_string()))
}

impl PyFeed {
    /// The next record that `convert` takes. Other threads run while the document is read.
    fn next<T: Send>(
        &self,
        py: Python<'_>,
        convert: impl Fn(Record) -> Option<T> + Send + Sync,
    ) -> PyResult<Option<T>> {
        let found = py.detach(|| {
            let mut feed = lock(&self.feed);
            loop {
                match feed.next() {
                    None => return Ok(None),
                    Some(Err(e)) => return Err(e),
                    Some(Ok(record)) => {
                        if let Some(found) = convert(record) {
                            return Ok(Some(found));
                        }
                    }
                }
            }
        });
        found.map_err(|e| error(&self.raised, &e))
    }

    fn with<T: Send>(&self, py: Python<'_>, f: impl FnOnce(&Inner) -> T + Send) -> T {
        // Another thread may hold the lock while it waits for the interpreter.
        py.detach(|| f(&lock(&self.feed)))
    }
}

fn object(py: Python<'_>, record: Record) -> PyResult<Py<PyAny>> {
    Ok(match record {
        Record::Delivery(r) => Py::new(py, Delivery(r))?.into_any(),
        Record::Frame(r) => Py::new(py, Frame(r))?.into_any(),
        Record::Journey(r) => Py::new(py, Journey(r))?.into_any(),
        Record::Vehicle(r) => Py::new(py, Vehicle(r))?.into_any(),
        Record::Situation(r) => Py::new(py, Situation(r))?.into_any(),
        Record::Other(level, element) => {
            let level = match level {
                Level::Root => "root",
                Level::Message => "message",
                Level::Delivery => "delivery",
                Level::Frame => "frame",
            };
            Py::new(py, Other { level, element: Py::new(py, Element(element))? })?.into_any()
        }
        _ => unreachable!("every kind of record has a class"),
    })
}

#[pymethods]
impl PyFeed {
    #[getter]
    fn header(&self, py: Python<'_>) -> Header {
        Header(self.with(py, |feed| feed.header().clone()))
    }
    #[getter]
    fn findings(&self, py: Python<'_>) -> PyFindings {
        self.with(py, |feed| feed.findings().into())
    }
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        self.next(py, Some)?.map(|record| object(py, record)).transpose()
    }
    fn journeys(slf: Py<Self>) -> Only {
        Only { feed: slf, kind: Wanted::Journeys }
    }
    fn vehicles(slf: Py<Self>) -> Only {
        Only { feed: slf, kind: Wanted::Vehicles }
    }
    fn situations(slf: Py<Self>) -> Only {
        Only { feed: slf, kind: Wanted::Situations }
    }
    fn __repr__(&self, py: Python<'_>) -> String {
        let (version, message) = self.with(py, |f| (f.header().version.clone(), f.header().message.clone()));
        format!(
            "<Feed SIRI {} {}>",
            version.as_deref().unwrap_or("?"),
            message.as_deref().unwrap_or("(empty)")
        )
    }
}

#[derive(Clone, Copy)]
enum Wanted {
    Journeys,
    Vehicles,
    Situations,
}

/// The records of one kind.
#[pyclass(name = "Records", frozen, module = "siri_transit")]
struct Only {
    feed: Py<PyFeed>,
    kind: Wanted,
}

#[pymethods]
impl Only {
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        let kind = self.kind;
        let found = self.feed.get().next(py, |record| {
            matches!(
                (kind, &record),
                (Wanted::Journeys, Record::Journey(_))
                    | (Wanted::Vehicles, Record::Vehicle(_))
                    | (Wanted::Situations, Record::Situation(_))
            )
            .then_some(record)
        });
        found?.map(|record| object(py, record)).transpose()
    }
}

#[pyclass(name = "Summary", frozen, get_all, module = "siri_transit")]
struct PySummary {
    header: Py<Header>,
    journeys: u64,
    vehicles: u64,
    situations: u64,
    others: u64,
    findings: PyFindings,
}

#[pymethods]
impl PySummary {
    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf.as_any(), "Summary", &["journeys", "vehicles", "situations", "others", "findings"])
    }
}

fn open(object: Py<PyAny>) -> (BufReader<Source>, Arc<Mutex<Option<PyErr>>>) {
    let raised = Arc::new(Mutex::new(None));
    (BufReader::with_capacity(1 << 16, Source { object, raised: raised.clone() }), raised)
}

/// The arguments of `read` and `check` as limits.
fn limits(
    record_bytes: Option<usize>,
    record_elements: Option<usize>,
    depth: Option<usize>,
    attributes: Option<usize>,
    findings: Option<usize>,
) -> Limits {
    let d = Limits::default();
    Limits {
        record_bytes: record_bytes.unwrap_or(d.record_bytes),
        record_elements: record_elements.unwrap_or(d.record_elements),
        depth: depth.unwrap_or(d.depth),
        attributes: attributes.unwrap_or(d.attributes),
        findings: findings.unwrap_or(d.findings),
    }
}

#[pyfunction]
#[pyo3(signature = (source, *, record_bytes=None, record_elements=None, depth=None, attributes=None, findings=None))]
fn read(
    py: Python<'_>,
    source: Py<PyAny>,
    record_bytes: Option<usize>,
    record_elements: Option<usize>,
    depth: Option<usize>,
    attributes: Option<usize>,
    findings: Option<usize>,
) -> PyResult<PyFeed> {
    let limits = limits(record_bytes, record_elements, depth, attributes, findings);
    let (input, raised) = open(source);
    match py.detach(|| siri_transit::read_with(input, limits)) {
        Ok(feed) => Ok(PyFeed { feed: Mutex::new(feed), raised }),
        Err(e) => Err(error(&raised, &e)),
    }
}

#[pyfunction]
#[pyo3(signature = (source, *, record_bytes=None, record_elements=None, depth=None, attributes=None, findings=None))]
fn check(
    py: Python<'_>,
    source: Py<PyAny>,
    record_bytes: Option<usize>,
    record_elements: Option<usize>,
    depth: Option<usize>,
    attributes: Option<usize>,
    findings: Option<usize>,
) -> PyResult<PySummary> {
    let limits = limits(record_bytes, record_elements, depth, attributes, findings);
    let (input, raised) = open(source);
    let summary = py.detach(|| siri_transit::check_with(input, limits)).map_err(|e| error(&raised, &e))?;
    Ok(PySummary {
        journeys: summary.journeys,
        vehicles: summary.vehicles,
        situations: summary.situations,
        others: summary.others,
        findings: (&summary.findings).into(),
        header: Py::new(py, Header(summary.header))?,
    })
}

#[pymodule(gil_used = false)]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("SiriError", m.py().get_type::<SiriError>())?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(read, m)?)?;
    m.add_function(wrap_pyfunction!(check, m)?)?;
    records::add(m)?;
    m.add_class::<Header>()?;
    m.add_class::<CallTime>()?;
    m.add_class::<Element>()?;
    m.add_class::<Attribute>()?;
    m.add_class::<Extra>()?;
    m.add_class::<Text>()?;
    m.add_class::<Other>()?;
    m.add_class::<PyFinding>()?;
    m.add_class::<PyFindings>()?;
    m.add_class::<PyFeed>()?;
    m.add_class::<Only>()?;
    m.add_class::<PySummary>()
}
