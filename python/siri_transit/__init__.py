"""Read and check SIRI (EN 15531): live journeys, vehicle positions and disruptions.

import siri_transit

for journey in siri_transit.read("et.xml.gz").journeys():
    for call in journey.calls():
        if call.departure:
            print(call.stop_point_ref, call.departure.time, call.departure.source)
"""

import gzip as _gzip
import io as _io
import os as _os
import zlib as _zlib

from . import _native
from ._native import *  # noqa: F403
from ._native import SiriError, __version__

__all__ = [name for name in dir(_native) if not name.startswith("_")]


class _File:
    """A binary source, unpacked while it is read when it is gzip. A file it has opened is closed at its end."""

    def __init__(self, source):
        self._own = None
        if isinstance(source, str) and source.lstrip().startswith("<"):
            raise TypeError("this is a document, not a path; pass it as bytes: document.encode()")
        if isinstance(source, (str, _os.PathLike)):
            self._own = source = open(source, "rb")
        elif isinstance(source, (bytes, bytearray, memoryview)):
            source = _io.BytesIO(source)
        elif not hasattr(source, "read"):
            raise TypeError(f"a path, bytes or a binary file is needed, not {type(source).__name__}")
        head = b""
        while len(head) < 2 and (more := source.read(2 - len(head))):
            if not isinstance(more, bytes):
                raise TypeError("the file has to be opened in binary mode")
            head += more
        self._data = _Rest(head, source.read)
        if head == b"\x1f\x8b":
            self._data = _gzip.GzipFile(fileobj=self._data)

    def read(self, size):
        if self._data is None:
            return b""
        try:
            data = self._data.read(size)
        except (_gzip.BadGzipFile, EOFError, _zlib.error) as error:
            raise SiriError(f"the gzip file is damaged: {error}") from error
        if not data:
            self._data = None
            self.close()
        return data

    def close(self):
        if self._own is not None:
            self._own.close()

    __del__ = close


class _Rest:
    """Gives back the bytes that were looked at, then the rest."""

    def __init__(self, head, read):
        self._head, self._read = head, read

    def read(self, size):
        if self._head:
            head, self._head = self._head[:size], self._head[size:]
            return head
        return self._read(size)


def read(source, **limits):
    """Read a document record by record from a path, bytes or a binary file, plain or gzip."""
    return _native.read(_File(source), **limits)


def check(source, **limits):
    """Read a document to its end and say what is in it and what is wrong with it."""
    return _native.check(_File(source), **limits)
