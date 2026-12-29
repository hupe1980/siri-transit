#!/usr/bin/env python3
"""Writes src/order.rs and src/codes.rs from the official schemas (run tools/reference.sh first).

Only names, their order and whether they are required are taken over; no text of the standard.
Stops when an older version orders the children of a typed element differently.
`--check` compares with the files instead of writing them.
"""

import io, re, subprocess, sys, tarfile
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
X = "{http://www.w3.org/2001/XMLSchema}"
VERSIONS = ["v2.3", "v2.2.1", "v2.1", "v2.0q"]

# Element name in this crate's tables: where the schema defines it (type, then inline elements).
ELEMENTS = {
    "ServiceDelivery": "ServiceDeliveryStructure",
    "EstimatedTimetableDelivery": "EstimatedTimetableDeliveryStructure",
    "VehicleMonitoringDelivery": "VehicleMonitoringDeliveryStructure",
    "SituationExchangeDelivery": "SituationExchangeDeliveryStructure",
    "EstimatedJourneyVersionFrame": "EstimatedVersionFrameStructure",
    "Situations": "SituationExchangeDeliveryStructure/Situations",
    "EstimatedVehicleJourney": "EstimatedVehicleJourneyStructure",
    "MonitoredVehicleJourney": "VehicleActivityStructure/MonitoredVehicleJourney",
    "RecordedCall": "RecordedCallStructure",
    "EstimatedCall": "EstimatedCallStructure",
    "PreviousCall": "PreviousCallStructure",
    "MonitoredCall": "MonitoredCallStructure",
    "OnwardCall": "OnwardCallStructure",
    "VehicleActivity": "VehicleActivityStructure",
    "ProgressBetweenStops": "ProgressBetweenStopsStructure",
    "FramedVehicleJourneyRef": "FramedVehicleJourneyRefStructure",
    "Location": "LocationStructure",
    "StopAssignment": "StopAssignmentStructure",
    "PredictionQuality": "PredictionQualityStructure",
    "PtSituationElement": "PtSituationElementStructure",
    "Source": "SituationSourceStructure",
    "SituationRef": "SituationRefStructure",
    "SituationFullRef": "SituationFullRefStructure",
    "RelatedToRef": "RelatedSituationStructure",
    "Period": "HalfOpenTimestampOutputRangeStructure",
    "InfoLink": "PtSituationElementStructure/InfoLinks/InfoLink",
    "Affects": "AffectsScopeStructure",
    "Operators": "AffectsScopeStructure/Operators",
    "AffectedOperator": "AffectedOperatorStructure",
    "AffectedNetwork": "AffectsScopeStructure/Networks/AffectedNetwork",
    "AffectedLine": "AffectedLineStructure",
    "AffectedRoute": "AffectedRouteStructure",
    "RouteStopPoints": "AffectedRouteStructure/StopPoints",
    "Direction": "DirectionStructure",
    "AffectedStopPoint": "AffectedStopPointStructure",
    "AffectedStopPlace": "AffectedStopPlaceStructure",
    "AffectedVehicleJourney": "AffectedVehicleJourneyStructure",
    "Consequence": "PtConsequenceStructure",
    "Blocking": "BlockingStructure",
    "Delays": "DelaysStructure",
    "PublishingActions": "ActionsStructure",
    "PublishingAction": "PublishingActionStructure",
    "PublishAtScope": "PublishingActionStructure/PublishAtScope",
    "PassengerInformationAction": "PassengerInformationActionStructure",
    "TextualContent": "TextualContentStructure",
    "DescriptionContent": "DescriptionContentStructure",
    "ConsequenceContent": "ConsequenceContentStructure",
    "RecommendationContent": "RecommendationContentStructure",
    "RemarkContent": "RemarkContentStructure",
}

CODES = {
    "CallStatus": ("CallStatusEnumeration", "How a call is going."),
    "ArrivalBoardingActivity": ("ArrivalBoardingActivityEnumeration", "Whether passengers may leave the vehicle."),
    "DepartureBoardingActivity": ("DepartureBoardingActivityEnumeration", "Whether passengers may board."),
    "Occupancy": ("OccupancyEnumeration", "How full a vehicle is."),
    "VehicleMode": ("VehicleModesOfTransportEnumeration", "Mode of transport."),
    "VehicleStatus": ("VehicleStatusEnumeration", "How the journey of a vehicle is going."),
    "ProgressRate": ("ProgressRateEnumeration", "How well a vehicle gets on."),
    "QualityIndex": ("QualityIndexEnumeration", "How reliable a statement is."),
    "SituationProgress": ("WorkflowStatusEnumeration", "Where a situation is in its life."),
    "Severity": ("SeverityEnumeration", "How severe a situation is."),
    "SourceType": ("SituationSourceTypeEnumeration", "How a situation became known."),
    "ReportType": ("ReportTypeEnumeration", "Kind of a situation report."),
    "Audience": ("AudienceEnumeration", "Whom a situation is meant for."),
    "ScopeType": ("ScopeTypeEnumeration", "What a situation is about."),
    "StopCondition": ("RoutePointTypeEnumeration", "Which use of a stop is affected."),
    "ServiceCondition": ("ServiceConditionEnumeration", "What a situation does to the service."),
    "Perspective": ("PerspectiveEnumeration", "Where a passenger is when a text applies."),
    "EndTimeStatus": ("EndTimeStatusEnumeration", "What an open end means."),
}


def load(tag):
    data = subprocess.run(
        ["git", "-C", ROOT / "reference/SIRI", "archive", f"refs/tags/{tag}", "xsd"],
        capture_output=True, check=True).stdout
    kinds = {"element": {}, "complexType": {}, "group": {}, "simpleType": {}}
    archive = tarfile.open(fileobj=io.BytesIO(data))
    # SIRI and IFOPT both define some type names; SIRI's come first.
    for member in sorted(archive, key=lambda m: ("ifopt" in m.name or "acsb" in m.name, m.name)):
        if member.name.endswith(".xsd") and not re.search("wsdl|datex|/gml", member.name):
            for node in ET.parse(archive.extractfile(member)).getroot():
                kinds.get(node.tag.replace(X, ""), {}).setdefault(node.get("name"), node)
    return kinds


def local(name):
    return name.split(":")[-1]


def children(schema, node, optional=False):
    """(name, required, repeating group) in document order."""
    for child in node:
        kind = child.tag.replace(X, "")
        opt = optional or child.get("minOccurs") == "0"
        if kind in ("sequence", "all", "complexContent", "choice"):
            yield from children(schema, child, opt or kind == "choice")
        elif kind == "group":
            yield from children(schema, schema["group"][local(child.get("ref"))], opt)
        elif kind in ("extension", "restriction"):
            base = local(child.get("base"))
            if kind == "extension" and base in schema["complexType"]:
                yield from children(schema, schema["complexType"][base], opt)
            yield from children(schema, child, opt)
        elif kind == "element":
            name = child.get("name") or local(child.get("ref"))
            declared = schema["element"].get(name)
            subs = [n for n, e in schema["element"].items() if local(e.get("substitutionGroup", "")) == name]
            abstract = child.get("ref") and declared is not None and declared.get("abstract") == "true"
            for each in subs if abstract and subs else [name]:
                yield each, not (opt or abstract)


def resolve(schema, path):
    first, *rest = path.split("/")
    node = schema["complexType"][first]
    for step in rest:
        found = next(e for n in expand(schema, node) for e in n.iter(X + "element")
                     if step in (e.get("name"), local(e.get("ref", ""))))
        found = schema["element"][step] if found.get("ref") else found
        inline = found.find(X + "complexType")
        node = inline if inline is not None else schema["complexType"][local(found.get("type"))]
    return node


def expand(schema, node):
    yield node
    for group in node.iter(X + "group"):
        if group.get("ref"):
            yield from expand(schema, schema["group"][local(group.get("ref"))])


def repeats(schema, path):
    """Whether a group of several children repeats, so that their order says nothing."""
    def inside(node):
        return any(n.get("maxOccurs", "1") != "1" and len(list(n)) > 1 or inside(n)
                   for n in node if n.tag in (X + "sequence", X + "choice"))
    return inside(resolve(schema, path))


PARTS = ("element", "group", "sequence", "choice", "all")


def nullable(schema, node):
    """Whether the node may be absent altogether."""
    kind = node.tag.replace(X, "")
    if node.get("minOccurs") == "0" or kind == "element":
        return node.get("minOccurs") == "0"
    inner = schema["group"][local(node.get("ref"))] if node.get("ref") else node
    parts = [nullable(schema, c) for c in inner if c.tag.replace(X, "") in PARTS]
    return any(parts) or not parts if kind == "choice" else all(parts)


def one_of(schema, node):
    """The elements of a choice that has to be made. Of a branch with several, those it requires."""
    for child in node:
        kind = child.tag.replace(X, "")
        if child.get("minOccurs") == "0":
            continue
        if kind == "choice" and not nullable(schema, child):
            branches = [list(children(schema, [b])) for b in child if b.tag.replace(X, "") in PARTS]
            # A branch that is a choice itself requires none in particular; then each of them will do.
            yield [name for branch in branches
                   for name in [n for n, required in branch if required] or [n for n, _ in branch]]
        elif kind == "group":
            yield from one_of(schema, schema["group"][local(child.get("ref"))])
        elif kind in ("sequence", "all", "complexContent"):
            yield from one_of(schema, child)
        elif kind in ("extension", "restriction"):
            base = local(child.get("base"))
            if kind == "extension" and base in schema["complexType"]:
                yield from one_of(schema, schema["complexType"][base])
            yield from one_of(schema, child)


def single(schema, node):
    """Names that may come once at most: one declaration, and nothing around it repeats."""
    found = {}
    def walk(node, many):
        for child in node:
            kind = child.tag.replace(X, "")
            repeated = many or child.get("maxOccurs", "1") != "1"
            if kind == "group":
                walk(schema["group"][local(child.get("ref"))], repeated)
            elif kind in ("sequence", "all", "complexContent", "choice"):
                walk(child, repeated)
            elif kind in ("extension", "restriction"):
                base = local(child.get("base"))
                if kind == "extension" and base in schema["complexType"]:
                    walk(schema["complexType"][base], repeated)
                walk(child, repeated)
            elif kind == "element":
                name = child.get("name") or local(child.get("ref"))
                found[name] = name not in found and not repeated
    walk(node, False)
    return {name for name, once in found.items() if once}


def table(schema, path):
    names, required = [], {}
    for name, req in children(schema, resolve(schema, path)):
        if name not in names:
            names.append(name)
        required[name] = req
    return names, [n for n in names if required[n]]


def tables(schemas):
    out = ["//! Names and order of the children of each typed element, from schema 2.3. Generated by `tools/order.py`.\n",
           "use crate::model::Table;\n"]
    for element, path in ELEMENTS.items():
        names, required = table(schemas["v2.3"], path)
        once = single(schemas["v2.3"], resolve(schemas["v2.3"], path))
        choices = list(one_of(schemas["v2.3"], resolve(schemas["v2.3"], path)))
        if len(choices) > 1:
            sys.exit(f"{element}: more than one choice, the table holds one")
        for tag in VERSIONS[1:]:
            try:
                old, old_required = table(schemas[tag], path)
            except (KeyError, StopIteration):
                print(f"  {element}: not in {tag}", file=sys.stderr)
                continue
            if len(choices) != len(list(one_of(schemas[tag], resolve(schemas[tag], path)))):
                sys.exit(f"{element}: the required choice differs in {tag}")
            a, b = [n for n in old if n in names], [n for n in names if n in old]
            if a != b:
                sys.exit(f"{element}: order differs in {tag}\n{a}\n{b}")
            gone = [n for n in old if n not in names]
            if gone:
                print(f"  {element}: only in {tag}: {gone}", file=sys.stderr)
            # It comes once only when no version repeats it.
            once -= set(old) - single(schemas[tag], resolve(schemas[tag], path))
            # A child is required only when every version requires it.
            required = [n for n in required if n in old_required]
        choice = ""
        if choices:
            quoted = ", ".join(f'"{n}"' for n in choices[0])
            words = "a delivery" if element == "ServiceDelivery" else "one of " + ", ".join(choices[0])
            choice = f'.one_of(&[{quoted}], "{words}")'
        many = [n for n in names if n not in once]
        if many:
            choice = f".many(&[{', '.join(f'{chr(34)}{n}{chr(34)}' for n in many)}])" + choice
        const = re.sub(r"(?<!^)(?=[A-Z])", "_", element).upper()
        out.append(f"pub(crate) const {const}: Table = Table::new(\n    &[{', '.join(f'{chr(34)}{n}{chr(34)}' for n in names)}],\n"
                   f"    &[{', '.join(f'{chr(34)}{n}{chr(34)}' for n in required)}],\n){choice}{'.repeating()' if repeats(schemas['v2.3'], path) else ''};")
    return "\n".join(out) + "\n"


def defaults(schemas):
    """What an element without content means."""
    found = {}
    def walk(schema, node):
        for child in node:
            if child.get("ref") and child.tag == X + "group":
                walk(schema, schema["group"][local(child.get("ref"))])
            elif child.tag == X + "element":
                declared = schema["element"].get(local(child.get("ref")), child) if child.get("ref") else child
                value = child.get("default") or declared.get("default")
                if value is not None:
                    found.setdefault(child.get("name") or local(child.get("ref")), set()).add(value)
            elif child.tag == X + "extension":
                base = schema["complexType"].get(local(child.get("base")))
                walk(schema, base if base is not None else [])
                walk(schema, child)
            else:
                walk(schema, child)
    for path in ELEMENTS.values():
        walk(schemas["v2.3"], resolve(schemas["v2.3"], path))
    if differ := {n: v for n, v in found.items() if len(v) > 1}:
        sys.exit(f"defaults differ: {differ}")
    rows = "".join(f'("{n}", "{v}"),\n' for n, (v,) in sorted(found.items()))
    return f"\n/// What an element without content means, by its name.\npub(crate) const DEFAULTS: &[(&str, &str)] = &[{rows}];\n"


def codes(schemas):
    out = ["//! Code lists of schema 2.3 and older. Generated by `tools/order.py`.\n", "use crate::value::codes;\n"]
    for name, (kind, doc) in CODES.items():
        values = []
        for tag in VERSIONS:
            node = schemas[tag]["simpleType"].get(kind)
            for e in node.iter(X + "enumeration") if node is not None else []:
                if e.get("value") not in values:
                    values.append(e.get("value"))
        rows = "".join(f'    {"Code" if v[0].isdigit() else ""}{v[0].upper()}{v[1:].replace("_", "")} = "{v}",\n' for v in values)
        out.append(f"codes! {{\n    /// {doc} Type `{kind}`.\n    {name}\n{rows}}}")
    return "\n".join(out) + "\n"


def main():
    schemas = {tag: load(tag) for tag in VERSIONS}
    drift = False
    for file, text in {"order.rs": tables(schemas) + defaults(schemas), "codes.rs": codes(schemas)}.items():
        path = ROOT / "src" / file
        text = subprocess.run(["rustfmt", "--edition", "2024", "--config-path", ROOT / "rustfmt.toml"],
                              input=text, capture_output=True, text=True, check=True).stdout
        if "--check" in sys.argv:
            drift |= path.read_text() != text
        else:
            path.write_text(text)
    sys.exit("src/order.rs or src/codes.rs is out of date" if drift else 0)


main()
