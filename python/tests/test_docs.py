"""The Python examples of the READMEs and the site run."""

import re
import tomllib
from pathlib import Path

import pytest
import siri_transit
from test_siri_transit import DISRUPTION, DOCUMENT

ROOT = Path(__file__).parents[2]
HOME = ROOT / "site/content/_index.md"
EXAMPLE = (ROOT / "site/static/example.xml").read_bytes()
PAGES = [ROOT / "README.md", ROOT / "python/README.md", *sorted((ROOT / "site/content").rglob("*.md"))]
EXAMPLES = [
    pytest.param(code, id=f"{page.relative_to(ROOT)}-{n}")
    for page in PAGES
    for n, code in enumerate(re.findall(r"```python\n(.*?)```", page.read_text(encoding="utf-8"), re.DOTALL))
]


@pytest.mark.parametrize("code", EXAMPLES)
def test_example(code, tmp_path, monkeypatch):
    (tmp_path / "example.xml").write_bytes(EXAMPLE)
    (tmp_path / "et.xml").write_bytes(DOCUMENT)
    (tmp_path / "sx.xml").write_bytes(DISRUPTION)
    monkeypatch.chdir(tmp_path)
    exec(compile(code, "example", "exec"), {})


def test_home_page_shows_what_its_code_prints(tmp_path, monkeypatch, capsys):
    text = HOME.read_text(encoding="utf-8")
    extra = tomllib.loads(text.split("+++")[1])["extra"]
    (tmp_path / "example.xml").write_bytes(EXAMPLE)
    monkeypatch.chdir(tmp_path)
    exec(re.search(r"```python\n(.*?)```", text, re.DOTALL)[1], {})
    assert capsys.readouterr().out.splitlines() == [
        f"{row['time']} {row['line']} {row['to']} {row['state']}" for row in extra["board"]
    ]
    assert [row["aimed"] for row in extra["board"]] == [
        f"{call.aimed_departure_time:%H:%M}"
        for journey in siri_transit.read(EXAMPLE).journeys()
        for call in journey.calls()
    ]
    aimed = b"T08:02:00+01:00"
    assert EXAMPLE.count(aimed) == 1
    (finding,) = siri_transit.check(EXAMPLE.replace(aimed, b"T08:02:00")).findings
    assert str(finding) == extra["finding"]
