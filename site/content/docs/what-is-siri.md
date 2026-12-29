+++
title = "What is SIRI?"
description = "SIRI (EN 15531) is the European standard for exchanging live public transport data. Its services, the structure of a message, versions, profiles and open feeds."
weight = 15

[extra]
seo_title = "What is SIRI (EN 15531)? Services, messages and open feeds"
+++

SIRI, the Service Interface for Real-time Information, is the European standard EN 15531 for live public transport data:
when a bus really comes, where it is, and what is disrupted. Control centres, operators, passenger information systems
and displays exchange it as XML. It builds on Transmodel, the European reference model for public transport, as does
NeTEx, the standard for planned timetables.

## The services

SIRI is a family of services, each with its own message. Three of them carry most open data:

| Service | Answers | Record in this library |
|---|---|---|
| ET, estimated timetable | When does each journey of today reach each stop? | `Journey` |
| VM, vehicle monitoring | Where is each vehicle now? | `Vehicle` |
| SX, situation exchange | What is disrupted, where, how long, and what do passengers need to know? | `Situation` |

The others are read as plain elements:

| Service | Content |
|---|---|
| PT, production timetable | the planned timetable of the day |
| SM and ST, stop monitoring and stop timetable | arrivals and departures of one stop, for displays |
| CM and CT, connection monitoring and timetable | whether a connecting vehicle waits |
| GM, general message | free messages |
| FM, facility monitoring | lifts, ticket machines and other equipment |
| CA, control actions | what the control centre has decided |

## A message

Every delivery has the same shape: who sent it and when, then one delivery for each service, then the records.

```xml
<Siri xmlns="http://www.siri.org.uk/siri" version="2.1">
  <ServiceDelivery>
    <ResponseTimestamp>2026-12-29T08:03:00+01:00</ResponseTimestamp>
    <ProducerRef>EXAMPLE</ProducerRef>
    <EstimatedTimetableDelivery version="2.1">
      <ResponseTimestamp>2026-12-29T08:03:00+01:00</ResponseTimestamp>
      <EstimatedJourneyVersionFrame>
        <RecordedAtTime>2026-12-29T08:03:00+01:00</RecordedAtTime>
        <EstimatedVehicleJourney>
          <LineRef>18</LineRef>
          <DirectionRef>out</DirectionRef>
          <DatedVehicleJourneyRef>trip-1802</DatedVehicleJourneyRef>
          <EstimatedCalls>
            <EstimatedCall>
              <StopPointRef>central</StopPointRef>
              <AimedDepartureTime>2026-12-29T08:02:00+01:00</AimedDepartureTime>
              <ExpectedDepartureTime>2026-12-29T08:07:00+01:00</ExpectedDepartureTime>
            </EstimatedCall>
          </EstimatedCalls>
        </EstimatedVehicleJourney>
      </EstimatedJourneyVersionFrame>
    </EstimatedTimetableDelivery>
  </ServiceDelivery>
</Siri>
```

| Term | Meaning |
|---|---|
| Journey | One trip of a vehicle on one day. |
| Call | One stop of a journey, with its times. `RecordedCall` has happened, `EstimatedCall` is still to come. |
| Aimed time | What the timetable says. |
| Expected time | What the producer predicts now. |
| Actual time | What happened. |
| Situation | A disruption or other event, with its reason, its validity and texts for passengers. |
| Reference, such as `LineRef` | An identifier from the planned timetable. The name behind it is often only there. |
| Producer and requestor | Who has the data, and who asks for them. |

## How data arrive

A consumer asks and gets an answer (request and response), or subscribes and is sent changes (publish and subscribe). Two
things surprise at first:

- **Parts.** A large answer comes in several messages. `MoreData` says that another one follows.
- **Changes only.** A message can hold only the calls that changed. A call that is missing is then unchanged, not cancelled.

SIRI Lite is a simpler variant for web clients, usually with JSON answers. This library is for the XML form.

It reads and writes the messages. How they travel, and the state between them, stay with your program.

## Versions

The edition of the standard from 2022 uses version 2.1 of the schema; the latest release of the schema is 2.3. Producers
move slowly: the feeds of Entur are in 2.0. This library knows the elements of 2.0 to 2.3 and does not need to be told
which version a document has.

## Profiles

The standard leaves much open, so countries and associations agree on what to send. A profile is still SIRI:

- **EPIP-RT**, CEN/TS 15531-7:2025, is the European passenger information profile for real-time data. It covers ET, SX, VM
  and FM.
- **VDV 736-2** is used in German-speaking countries for disruptions. It builds on SIRI SX 2.1.
- **The Nordic SIRI Profile**, earlier the Norwegian one, describes the feeds of Entur.

## Where to find data

In the European Union, live travel data are published through the National Access Point of each country, under
[Regulation (EU) 2017/1926](https://eur-lex.europa.eu/eli/reg_del/2017/1926/eng), amended by
[Regulation (EU) 2024/490](https://eur-lex.europa.eu/eli/reg_del/2024/490/oj/eng). Not every country uses SIRI for all of
them. Some feeds to begin with:

| Feed | Services | Access |
|---|---|---|
| [Entur, Norway](https://developer.entur.no/open-data/realtime.md) | ET, VM, SX | open, no key |
| [GTFS.be, Belgium](https://gtfs.be/realtime.html) | ET, VM, SX | open, over ZeroMQ |
| [opentransportdata.swiss, Switzerland](https://opentransportdata.swiss/en/cookbook/realtime-prediction-cookbook/) | ET, PT, SX | with a key, free within limits |

## Read more

- [The official schemas and examples](https://github.com/TransmodelEcosystem/SIRI)
- [SIRI, VDV and GTFS Realtime compared](@/docs/siri-and-vdv.md)
