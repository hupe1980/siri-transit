import gc
import gzip
import io
import json
import subprocess
import sys
import threading
import warnings
from datetime import datetime, timedelta, timezone

import pytest
import siri_transit
from siri_transit.__main__ import main

HEAD = (
    '<Siri xmlns="http://www.siri.org.uk/siri" version="2.1"><ServiceDelivery>'
    "<ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><EstimatedTimetableDelivery>"
    "<ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><EstimatedJourneyVersionFrame>"
    "<RecordedAtTime>2026-12-29T08:00:00+01:00</RecordedAtTime>"
)
JOURNEY = (
    "<EstimatedVehicleJourney><LineRef>L1</LineRef><DirectionRef>out</DirectionRef>"
    "<DatedVehicleJourneyRef>J1</DatedVehicleJourneyRef><EstimatedCalls><EstimatedCall>"
    "<StopPointRef>A</StopPointRef><AimedDepartureTime>2026-12-29T08:10:00+01:00</AimedDepartureTime>"
    "<ExpectedDepartureTime>2026-12-29T08:12:00+01:00</ExpectedDepartureTime>"
    "<DepartureStatus>delayed</DepartureStatus></EstimatedCall></EstimatedCalls></EstimatedVehicleJourney>"
)
TAIL = "</EstimatedJourneyVersionFrame></EstimatedTimetableDelivery></ServiceDelivery></Siri>"
DOCUMENT = (HEAD + JOURNEY + TAIL).encode()
DISRUPTION = b"""<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><SituationExchangeDelivery><Situations>
  <PtSituationElement><ValidityPeriod><StartTime>2026-12-29T08:00:00+01:00</StartTime></ValidityPeriod>
  <Summary xml:lang="en">No trains</Summary></PtSituationElement>
  </Situations></SituationExchangeDelivery></ServiceDelivery></Siri>"""


class Slow(io.RawIOBase):
    """Gives one byte at a time and has nothing but read."""

    def __init__(self, data):
        self.data, self.at = data, 0

    def read(self, size=-1):
        self.at += 1
        return self.data[self.at - 1 : self.at]


@pytest.mark.parametrize("pack", [bytes, gzip.compress])
@pytest.mark.parametrize("kind", ["str", "path", "bytes", "memoryview", "file", "slow"])
def test_every_source_plain_and_gzip(tmp_path, pack, kind):
    data = pack(DOCUMENT)
    path = tmp_path / "et"
    path.write_bytes(data)
    source = {
        "str": str(path),
        "path": path,
        "bytes": data,
        "memoryview": memoryview(data),
        "file": io.BytesIO(data),
        "slow": Slow(data),
    }[kind]
    feed = siri_transit.read(source)
    assert feed.header.version == "2.1"
    assert [journey.id for journey in feed.journeys()] == ["J1"]
    assert not feed.findings


def test_values_are_what_python_has():
    (journey,) = siri_transit.read(DOCUMENT).journeys()
    (call,) = journey.calls()
    assert call.departure.time.isoformat() == "2026-12-29T08:12:00+01:00"
    assert call.departure.time.utcoffset() == timedelta(hours=1)
    assert (call.departure.source, call.departure.delay_seconds) == ("expected", 120)
    assert call.departure_status == "delayed"
    assert call.arrival is None and not call.is_cancelled
    assert repr(journey).startswith("Journey(line_ref='L1'")
    assert (journey.id, journey.day) == ("J1", None)


def test_without_news_there_is_no_delay():
    planned = DOCUMENT.replace(
        b"<ExpectedDepartureTime>2026-12-29T08:12:00+01:00</ExpectedDepartureTime>", b""
    )
    ((call,),) = [journey.calls() for journey in siri_transit.read(planned).journeys()]
    assert (call.departure.source, call.departure.delay_seconds) == ("aimed", None)


def test_records_are_compared_and_become_plain_values():
    first, second = (next(siri_transit.read(DOCUMENT).journeys()) for _ in range(2))
    assert first == second and first is not second
    assert first != next(siri_transit.read(DOCUMENT.replace(b"L1", b"L2")).journeys())
    plain = first.to_dict()
    assert plain["line_ref"] == "L1" and plain["monitored"] is None
    (call,) = plain["estimated_calls"]
    assert call["departure_status"] == "delayed"
    assert call["aimed_departure_time"] == first.calls()[0].aimed_departure_time
    json.dumps(plain, default=str)
    situation = next(siri_transit.read(DISRUPTION).situations())
    assert situation.to_dict()["summary"] == [{"value": "No trains", "lang": "en", "overridden": None}]


def test_a_refused_delivery_is_a_finding():
    refused = DOCUMENT.replace(
        b"<EstimatedJourneyVersionFrame>", b"<Status>false</Status><EstimatedJourneyVersionFrame>"
    )
    feed = siri_transit.read(refused)
    list(feed.journeys())
    assert "error reported by the producer" in feed.findings.counts


def test_all_records_in_order():
    names = [type(record).__name__ for record in siri_transit.read(DOCUMENT)]
    assert names == ["Delivery", "Frame", "Journey"]


def test_check_counts_and_names_the_faults():
    broken = DOCUMENT.replace(b"08:12:00+01:00", b"08:12:00")
    summary = siri_transit.check(broken)
    assert summary.journeys == 1
    assert summary.findings and summary.findings.counts == {"invalid value": 1}
    (finding,) = summary.findings
    assert finding.record == "EstimatedVehicleJourney[1] J1"
    assert finding.path == "EstimatedCalls/EstimatedCall/ExpectedDepartureTime"
    (journey,) = siri_transit.read(broken).journeys()
    assert journey.calls()[0].extra.get("ExpectedDepartureTime").text == "2026-12-29T08:12:00"


def test_errors():
    with pytest.raises(siri_transit.SiriError, match="VDV 453/454"):
        siri_transit.read(b"<DatenAbrufenAntwort/>")
    with pytest.raises(siri_transit.SiriError, match="cut off"):
        list(siri_transit.read(DOCUMENT[:-9]))
    with pytest.raises(FileNotFoundError):
        siri_transit.read("no such file")
    with pytest.raises(TypeError):
        siri_transit.read(3)
    with pytest.raises(TypeError, match="binary"):
        siri_transit.read(io.StringIO("<Siri/>"))


def test_what_the_source_raises_comes_through():
    class Broken:
        def __init__(self):
            self.first = True

        def read(self, size):
            if self.first:
                self.first = False
                return b"<S"
            raise ConnectionResetError("gone")

    with pytest.raises(ConnectionResetError, match="gone"):
        siri_transit.read(Broken())


def test_a_damaged_gzip_file_is_an_error_of_the_document(tmp_path, capsys):
    packed = gzip.compress(DOCUMENT)
    for damaged in [packed[:-20], packed[:10] + b"\xff" * 50, packed[:-8] + b"\0" * 8]:
        with pytest.raises(siri_transit.SiriError, match="gzip"):
            siri_transit.check(damaged)
        path = tmp_path / "damaged.gz"
        path.write_bytes(damaged)
        assert main([str(path)]) == 2
    with pytest.raises(TypeError, match="encode"):
        siri_transit.check(DOCUMENT.decode())


def test_findings_are_a_sequence():
    findings = siri_transit.check(DOCUMENT.replace(b"<LineRef>", b"<Foo/><LineRef>", 1)).findings
    assert len(findings) == len(list(findings)) == findings.total > 0
    assert str(findings[0]) == str(findings[:1][0])


def test_a_situation_is_valid_in_its_periods():
    situation = next(siri_transit.read(DISRUPTION).situations())
    assert situation.is_valid_at(datetime(2026, 12, 29, 7, tzinfo=timezone.utc))
    assert not situation.is_valid_at(datetime(2026, 12, 29, 6, 59, 59, tzinfo=timezone.utc))
    with pytest.raises(ValueError, match="zone"):
        situation.is_valid_at(datetime(2026, 12, 29))


def test_limits_hold_for_unpacked_bytes():
    bomb = gzip.compress(HEAD.encode() + b"<EstimatedVehicleJourney><LineRef>" + b"x" * 50_000_000)
    with pytest.raises(siri_transit.SiriError, match="record_bytes"):
        siri_transit.check(bomb, record_bytes=1_000_000)


def test_a_file_is_closed(tmp_path):
    path = tmp_path / "et.xml"
    path.write_bytes(DOCUMENT)
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        siri_transit.check(path)
        gc.collect()
        # At the end of the data, not only when the object goes.
        source = siri_transit._File(path)
        while source.read(1000):
            pass
        assert source._own.closed and source.read(1) == b""


def test_two_threads_share_a_feed():
    feed = siri_transit.read((HEAD + JOURNEY * 2000 + TAIL).encode())
    found = []
    threads = [threading.Thread(target=lambda: found.extend(feed.journeys())) for _ in range(4)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=30)
    assert len(found) == 2000


@pytest.mark.parametrize(
    "data, status", [(DOCUMENT, 0), (DOCUMENT.replace(b"08:12:00+01:00", b"soon"), 1), (b"<html/>", 2)]
)
def test_command(data, status):
    command = [sys.executable, "-m", "siri_transit", "-"]
    done = subprocess.run(command, input=data, capture_output=True, timeout=60)
    assert done.returncode == status, done.stderr


def test_command_says_when_more_follows(tmp_path, capsys):
    path = tmp_path / "et.xml"
    path.write_bytes(
        DOCUMENT.replace(
            b"<EstimatedTimetableDelivery>", b"<MoreData>true</MoreData><EstimatedTimetableDelivery>"
        )
    )
    assert main([str(path)]) == 0
    assert "not complete" in capsys.readouterr().out
