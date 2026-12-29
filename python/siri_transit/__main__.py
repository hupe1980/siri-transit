"""siri-transit FILE...: print what is in SIRI files and what is wrong with them."""

import argparse
import sys

from . import SiriError, __version__, check


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="siri-transit",
        description="Check SIRI files. The exit status is 0 without findings, 1 with findings "
        "and 2 when a file cannot be read.",
    )
    parser.add_argument("files", nargs="+", metavar="FILE", help="XML, plain or gzip; - is standard input")
    parser.add_argument("--version", action="version", version=__version__)
    status = 0
    for name in parser.parse_args(arguments).files:
        try:
            summary = check(sys.stdin.buffer if name == "-" else name)
        except (SiriError, OSError) as error:
            print(f"{name}: {error}", file=sys.stderr)
            status = 2
            continue
        print(
            f"{name}: SIRI {summary.header.version or 'without version'}, {summary.journeys} journeys, "
            f"{summary.vehicles} vehicles, {summary.situations} situations, {summary.others} other elements, "
            f"{summary.findings.total} findings"
        )
        if summary.header.more_data:
            print("  not complete: the producer has more data, ask again")
        for finding in summary.findings:
            print(f"  {finding}")
        for kind, count in summary.findings.counts.items():
            print(f"  {count} x {kind}")
        if summary.findings:
            status = max(status, 1)
    return status


if __name__ == "__main__":
    sys.exit(main())
